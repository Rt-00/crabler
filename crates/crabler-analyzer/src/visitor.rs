use syn::visit::{self, Visit};

#[derive(Debug, Default)]
pub struct UnsafeCounter {
    pub unsafe_blocks: i32,
    pub unsafe_fns: i32,
    pub unsafe_impls: i32,
    pub extern_blocks: i32,
    pub macro_rules_count: i32,
}

/// Percorre a AST contando construções de interesse.
///
/// Usamos syn com a feature `full` em vez de regex sobre o texto porque
/// a diferença importa: `// unsafe` em comentário, `unsafe` dentro de
/// string literal, e `unsafe` como parte de identificador seriam todos
/// falsos positivos numa busca textual. Sobre um corpus grande esse
/// ruído destruiria qualquer análise comparativa.
impl<'ast> Visit<'ast> for UnsafeCounter {
    fn visit_expr_unsafe(&mut self, node: &'ast syn::ExprUnsafe) {
        self.unsafe_blocks += 1;
        visit::visit_expr_unsafe(self, node);
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        if node.sig.unsafety.is_some() {
            self.unsafe_fns += 1;
        }
        visit::visit_item_fn(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        if node.sig.unsafety.is_some() {
            self.unsafe_fns += 1;
        }
        visit::visit_impl_item_fn(self, node);
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        if node.sig.unsafety.is_some() {
            self.unsafe_fns += 1;
        }
        visit::visit_trait_item_fn(self, node);
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if node.unsafety.is_some() {
            self.unsafe_impls += 1;
        }
        visit::visit_item_impl(self, node);
    }

    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        if node.unsafety.is_some() {
            self.unsafe_impls += 1;
        }
        visit::visit_item_trait(self, node);
    }

    fn visit_item_foreign_mod(&mut self, node: &'ast syn::ItemForeignMod) {
        self.extern_blocks += 1;
        visit::visit_item_foreign_mod(self, node);
    }

    fn visit_item_macro(&mut self, node: &'ast syn::ItemMacro) {
        // `macro_rules! foo { ... }` aparece como ItemMacro cujo path
        // é literalmente `macro_rules`.
        if node.mac.path.is_ident("macro_rules") {
            self.macro_rules_count += 1;
        }
        visit::visit_item_macro(self, node);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use syn::visit::Visit;

    fn count(src: &str) -> UnsafeCounter {
        let file = syn::parse_file(src).expect("test source must parse");
        let mut c = UnsafeCounter::default();
        c.visit_file(&file);
        c
    }

    #[test]
    fn counts_unsafe_blocks() {
        let c = count(
            r#"
            fn a() { unsafe { std::ptr::null::<u8>(); } }
            fn b() { unsafe { } unsafe { } }
        "#,
        );
        assert_eq!(c.unsafe_blocks, 3);
    }

    #[test]
    fn ignores_unsafe_in_comments_and_strings() {
        let c = count(
            r#"
            // unsafe { }
            /* unsafe { } */
            fn a() { let _ = "unsafe { }"; }
        "#,
        );
        assert_eq!(c.unsafe_blocks, 0);
        assert_eq!(c.unsafe_fns, 0);
    }

    #[test]
    fn counts_unsafe_fns_in_all_positions() {
        let c = count(
            r#"
            unsafe fn free() {}
            struct S;
            impl S { unsafe fn method(&self) {} }
            trait T { unsafe fn required(&self); }
        "#,
        );
        assert_eq!(c.unsafe_fns, 3);
    }

    #[test]
    fn counts_unsafe_impls_and_traits() {
        let c = count(
            r#"
            struct S;
            unsafe impl Send for S {}
            unsafe trait Dangerous {}
        "#,
        );
        assert_eq!(c.unsafe_impls, 2);
    }

    #[test]
    fn counts_extern_blocks_and_macro_rules() {
        let c = count(
            r#"
            extern "C" { fn abs(i: i32) -> i32; }
            macro_rules! m { () => {} }
        "#,
        );
        assert_eq!(c.extern_blocks, 1);
        assert_eq!(c.macro_rules_count, 1);
    }
}
