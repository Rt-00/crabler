from pydantic_settings import BaseSettings, SettingsConfigDict


class Settings(BaseSettings):
    model_config = SettingsConfigDict(env_prefix="CRABLER_", env_file=".env")

    database_url: str = "postgres://crabler:crabler@localhost:5433/crabler"
    batch_size: int = 50_000


settings = Settings()
