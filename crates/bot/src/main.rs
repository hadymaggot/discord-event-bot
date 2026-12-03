mod commands;
mod embeds;
mod rsvp;
mod scheduler;
mod translate_ui;

use std::sync::Arc;

use serenity::all::GatewayIntents;
use sqlx::PgPool;
use translate::{LibreTranslateClient, Translator};

pub struct Data {
    pub pool: PgPool,
    pub translator: Arc<dyn Translator>,
    pub default_timezone: String,
}

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Context<'a> = poise::Context<'a, Data, Error>;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let token = std::env::var("DISCORD_BOT_TOKEN").expect("DISCORD_BOT_TOKEN is required in .env");
    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL is required in .env");
    let libretranslate_url = std::env::var("LIBRETRANSLATE_URL")
        .unwrap_or_else(|_| "http://libretranslate:5000".to_string());
    let default_timezone =
        std::env::var("DEFAULT_TIMEZONE").unwrap_or_else(|_| "Asia/Jakarta".to_string());

    let pool: PgPool = db::connect_and_migrate(&database_url).await?;
    tracing::info!("database connection ready, migrations applied");

    let translator: Arc<dyn Translator> = Arc::new(LibreTranslateClient::new(libretranslate_url));

    // The scheduler only needs Discord's REST HTTP API, not the gateway, so it can start
    // right away, even before (or without) the gateway client connecting.
    let http_for_scheduler = Arc::new(serenity::http::Http::new(&token));
    {
        let pool = pool.clone();
        let translator = translator.clone();
        let http = http_for_scheduler.clone();
        tokio::spawn(async move {
            scheduler::run_forever(pool, http, translator).await;
        });
    }

    // GUILDS covers slash commands. MESSAGE_CONTENT is required by the "Translate" context
    // menu command: without it, Discord blanks out `content`/`embeds` on any message object
    // the bot fetches or receives that it isn't mentioned in -- this is a privileged intent
    // that must also be turned on in the Discord Developer Portal (Bot > Privileged Gateway
    // Intents > Message Content Intent), code alone is not enough.
    let intents = GatewayIntents::GUILDS | GatewayIntents::MESSAGE_CONTENT;

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![
                commands::event_setup(),
                commands::event_add(),
                commands::event_list(),
                commands::event_delete(),
                commands::translate(),
            ],
            event_handler: |ctx, event, framework, data| {
                Box::pin(async move {
                    rsvp::handle_event(ctx, event, framework, data).await?;
                    translate_ui::handle_event(ctx, event, framework, data).await?;
                    Ok(())
                })
            },
            ..Default::default()
        })
        .setup(move |ctx, _ready, framework| {
            Box::pin(async move {
                poise::builtins::register_globally(ctx, &framework.options().commands).await?;
                tracing::info!("slash commands registered globally");
                Ok(Data {
                    pool,
                    translator,
                    default_timezone,
                })
            })
        })
        .build();

    let mut client = serenity::Client::builder(&token, intents)
        .framework(framework)
        .await?;

    client.start().await?;
    Ok(())
}
