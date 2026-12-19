use dotenv::dotenv;
use library::football::{list_emoji_names, sync_emojis};
use serenity::utils::read_image;
use std::env;
use std::fmt::Write;

use serenity::async_trait;
use serenity::http::Http;
use serenity::model::application::interaction::Interaction;
use serenity::model::application::interaction::InteractionResponseType;
use serenity::model::channel::Message;
use serenity::model::gateway::Ready;
use serenity::model::id::GuildId;
use serenity::prelude::{Client, Context, EventHandler, GatewayIntents};

use library::database::DB;

mod commands;

struct Bot {
    database: DB,
    guild_id: GuildId,
}

// Access levels: 0 = pooler, 1 = admin.
#[rustfmt::skip]
fn required_access(name: &str) -> Option<i64> {
    Some(match name {
        "semaine"         => commands::matches::ACCESS,
        "choix"           => commands::picks::ACCESS,
        "resultat"        => commands::results::ACCESS,
        "saison"          => commands::season::ACCESS,
        "stats"           => commands::stats::ACCESS,
        "equipe"          => commands::team::ACCESS,
        "blame"           => commands::blame::ACCESS,
        "features"        => commands::features::ACCESS,
        "capsule"         => commands::capsule::ACCESS,
        "eliminatoires"   => commands::eliminatoires::ACCESS,
        _                 => return None,
    })
}

#[async_trait]
impl EventHandler for Bot {
    async fn message(&self, ctx: Context, msg: Message) {
        if msg.content == "!allo" {
            let reply = format!("Salut, {}!", msg.author.name);
            if let Err(reason) = msg.channel_id.say(&ctx.http, reply).await {
                println!("![Handler] Handler message error : {:?}", reason);
            }
        }
    }

    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        let Interaction::ApplicationCommand(cmd) = interaction else {
            return;
        };
        if cmd.guild_id != Some(self.guild_id) {
            return;
        }

        let refusal = match required_access(&cmd.data.name) {
            None => Some("Cette commande est invalide."),
            Some(required) => {
                // No user has the Discord id 0, so an id that doesn't fit gets the default access level.
                let discord_id = i64::try_from(cmd.user.id.0).unwrap_or(0);
                match self.database.fetch_access_level(discord_id).await {
                    Ok(level) if level < required => Some("Cette commande est réservée aux admins."),
                    Ok(_) => None,
                    Err(reason) => {
                        println!("![Handler] Could not check access level : {:?}", reason);
                        Some("Une erreur s'est produite avec la commande.")
                    },
                }
            },
        };

        if let Some(text) = refusal {
            if let Err(reason) = cmd
                .create_interaction_response(&ctx.http, |res| {
                    res.kind(InteractionResponseType::ChannelMessageWithSource)
                        .interaction_response_data(|m| m.ephemeral(true).content(text))
                })
                .await
            {
                println!("![Handler] Cannot respond to slash command : {:?}", reason);
            }
            return;
        }

        #[rustfmt::skip]
        match cmd.data.name.as_str() {
            "semaine"         => commands::matches::run(ctx, &cmd, &self.database).await,
            "choix"           => commands::picks::run(ctx, &cmd, &self.database).await,
            "resultat"        => commands::results::run(ctx, &cmd, &self.database).await,
            "saison"          => commands::season::run(ctx, &cmd, &self.database).await,
            "stats"           => commands::stats::run(ctx, &cmd, &self.database).await,
            "equipe"          => commands::team::run(ctx, &cmd, &self.database).await,
            "blame"           => commands::blame::run(ctx, &cmd, &self.database).await,
            "features"        => commands::features::run(ctx, &cmd, &self.database).await,
            "capsule"         => commands::capsule::run(ctx, &cmd, &self.database).await,
            "eliminatoires"   => commands::eliminatoires::run(ctx, &cmd, &self.database).await,
            _                 => println!("![Handler] Command not implemented!"),
        };
    }

    async fn ready(&self, ctx: Context, ready: Ready) {
        println!("[Handler] ({}) {} is connected w/ version: {}\n", ready.user.id, ready.user.name, ready.version);

        let emojis = match self.guild_id.emojis(&ctx.http).await {
            Ok(emojis) => emojis,
            Err(reason) => {
                println!("![Handler] Could not fetch all server emojis : {:?}", reason);
                return;
            },
        };
        sync_emojis(&emojis);

        let registered = self
            .guild_id
            .set_application_commands(&ctx.http, |cmds| {
                cmds.create_application_command(commands::matches::register)
                    .create_application_command(commands::picks::register)
                    .create_application_command(commands::results::register)
                    .create_application_command(commands::season::register)
                    .create_application_command(commands::stats::register)
                    .create_application_command(commands::team::register)
                    .create_application_command(commands::blame::register)
                    .create_application_command(commands::features::register)
                    .create_application_command(commands::capsule::register)
                    .create_application_command(commands::eliminatoires::register)
            })
            .await;

        match registered {
            Ok(commands) => {
                println!("[Handler] Here are the available commands:");
                for command in &commands {
                    println!("\t-{}", command.name);
                }
            },
            Err(reason) => println!("![Handler] Could not set application commands in Discord Guild : {:?}", reason),
        }
    }
}

async fn reset_emojis(token: &str, guild: GuildId, prefix: &str) {
    let http = Http::new(token);
    let emojis = guild
        .emojis(&http)
        .await
        .expect("![SYNC-EMOJIS] Could not fetch all server emojis");
    let names = list_emoji_names();

    for e in &emojis {
        if !names.contains(&e.name.as_str()) {
            continue;
        }

        match guild.delete_emoji(&http, e.id).await {
            Ok(_) => println!("[SYNC-EMOJIS] Successfully deleted emoji {} -> {}", e.id, e.name),
            Err(err) => println!("[SYNC-EMOJIS] Could not delete emoji {} -> {} : {err}", e.id, e.name),
        }
    }

    let mut path = String::new();
    for &name in names {
        path.clear();
        let _ = write!(path, "./web/public/teams/{prefix}{name}.png");

        let img = match read_image(&path) {
            Ok(img) => img,
            Err(e) => {
                println!("[SYNC-EMOJIS] Skipping {name}, can't read {path} : {e}");
                continue;
            },
        };

        match guild.create_emoji(&http, name, &img).await {
            Ok(emoji) => println!("[SYNC-EMOJIS] Successfully added new emoji {} -> {}", emoji.id, emoji.name),
            Err(err) => println!("[SYNC-EMOJIS] Could not create emoji {} : {err}", name),
        }
    }
}

#[tokio::main]
async fn main() {
    dotenv().ok();

    let token = env::var("DISCORD_TOKEN").expect("![MAIN] Cannot find 'DISCORD_TOKEN' in env");
    let guild_id = GuildId(
        env::var("GUILD_ID")
            .expect("![MAIN] Cannot find 'GUILD_ID' in env")
            .parse()
            .expect("![MAIN] Cannot parse 'GUILD_ID'"),
    );

    if env::args().any(|v| v == "--sync-emojis") {
        let prefix = env::var("EMOJI_PREFIX").expect("![MAIN] Cannot find 'EMOJI_PREFIX' in env");
        reset_emojis(&token, guild_id, &prefix).await;
        return;
    }

    let intents = GatewayIntents::GUILD_MESSAGES
        | GatewayIntents::DIRECT_MESSAGES
        | GatewayIntents::MESSAGE_CONTENT
        | GatewayIntents::GUILD_EMOJIS_AND_STICKERS;

    let mut client = Client::builder(token, intents)
        .event_handler(Bot {
            database: DB::init().await,
            guild_id,
        })
        .await
        .expect("![MAIN] Could not create client");

    if let Err(reason) = client.start().await {
        println!("![MAIN] Client error : {:?}", reason);
    }
}
