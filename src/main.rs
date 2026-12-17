use dotenv::dotenv;
use library::football::{list_emoji_names, sync_emojis};
use serenity::utils::read_image;
use std::env;

use serenity::async_trait;
use serenity::model::application::interaction::Interaction;
use serenity::model::application::interaction::InteractionResponseType;
use serenity::model::channel::Message;
use serenity::model::gateway::Ready;
use serenity::model::id::GuildId;
use serenity::prelude::*;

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
        if let Interaction::ApplicationCommand(cmd) = interaction {
            if !cmd.guild_id.map_or(false, |gid| gid == self.guild_id) {
                return;
            }

            let cmd_access = required_access(&cmd.data.name);
            if cmd_access.is_none() {
                if let Err(reason) = cmd
                    .create_interaction_response(&ctx.http, |res| {
                        res.kind(InteractionResponseType::ChannelMessageWithSource)
                            .interaction_response_data(|m| m.ephemeral(true).content("Cette commande est invalide."))
                    })
                    .await
                {
                    println!("![Handler] Cannot respond to slash command : {:?}", reason);
                }
                return;
            }

            let user_access = self.database.fetch_access_level(cmd.user.id.0 as i64).await;
            if user_access < cmd_access.unwrap() {
                if let Err(reason) = cmd
                    .create_interaction_response(&ctx.http, |res| {
                        res.kind(InteractionResponseType::ChannelMessageWithSource)
                            .interaction_response_data(|m| {
                                m.ephemeral(true).content("Cette commande est réservée aux admins.")
                            })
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
    }

    async fn ready(&self, ctx: Context, ready: Ready) {
        println!("[Handler] ({}) {} is connected w/ version: {}\n", ready.user.id, ready.user.name, ready.version);

        let emojis = self
            .guild_id
            .emojis(&ctx.http)
            .await
            .expect("![Handler] Could not fetch all server emojis");
        sync_emojis(&emojis);

        let commands = GuildId::set_application_commands(&self.guild_id, &ctx.http, |cmds| {
            cmds.create_application_command(|cmd| commands::matches::register(cmd))
                .create_application_command(|cmd| commands::picks::register(cmd))
                .create_application_command(|cmd| commands::results::register(cmd))
                .create_application_command(|cmd| commands::season::register(cmd))
                .create_application_command(|cmd| commands::stats::register(cmd))
                .create_application_command(|cmd| commands::team::register(cmd))
                .create_application_command(|cmd| commands::blame::register(cmd))
                .create_application_command(|cmd| commands::features::register(cmd))
                .create_application_command(|cmd| commands::capsule::register(cmd))
                .create_application_command(|cmd| commands::eliminatoires::register(cmd))
        })
        .await
        .expect("![Handler] Could not set application commands in Discord Guild");

        println!("[Handler] Here are the available commands:");
        commands.iter().for_each(|c| println!("\t-{}", c.name));

        /*
        spawn(async move {
            let db = DB::new().await;

            if let Ok(hook_url) = env::var("WEEKLY_WEBHOOK") {
                let hook = Webhook::from_url(&ctx.http, hook_url.as_str()).await.unwrap();
                println!("[Handler] Webhook created and ready to fire");

                loop {
                    let now = Local::now();

                    if now.weekday() == Weekday::Tue && now.hour() == 13 {
                        let poolid = env::var("POOL_ID")
                            .expect("![Handler] Could not find env var 'POOL_ID'").parse()
                            .expect("![Handler] Could not parse pool_id to int");
                        let season = env::var("CONF_SEASON")
                            .expect("![Handler] Cannot find 'CONF_SEASON' in env").parse()
                            .expect("![Handler] Could not parse 'CONF_SEASON' to u16");
                        let week = db.find_week(&poolid, &season).await
                            .expect("![Handler] Could not find current week from DB");

                        let matches = weekly_matches_message(&season, &week).await;
                        let results = weekly_results_message(&db, &poolid, &season, &week).await;

                        hook.execute(&ctx.http, false, |m| {
                            m.content(matches)
                        }).await.unwrap();

                        hook.execute(&ctx.http, false, |m| {
                            m.content(results)
                        }).await.unwrap();

                        tokio::time::sleep(Duration::from_secs(3600)).await;
                    }
                    else {
                        tokio::time::sleep(Duration::from_secs(600)).await;
                    }
                }
            }
        });
        */
    }
}

/*
async fn weekly_matches_message(season: &u16, week: &i64) -> String {
    const VS_EMOJI: &str = "<:VS:1102123108187525130>";
    let matches = get_week(&season, &week).await;

    matches.into_iter().fold(String::new(), |mut out, m| {
        let aemoji = get_emoji(m.away_team.as_str());
        let hemoji = get_emoji(m.home_team.as_str());

            let (ascore, hscore, aline, hline) = if let (Some(a), Some(h)) = (m.away_score, m.home_score) {
                (a.to_string(), h.to_string(),
                    a > h, h > a)
            }
            else {
                ("--".to_string(), "--".to_string(),
                    false, false)
            };

        out.push_str(format!("<:{}:{}> {} {} {} <:{}:{}>\n",
            m.away_team, aemoji,
            if aline { format!("__`{:02}`__", ascore) } else { format!("`{:02}`", ascore) },
            VS_EMOJI,
            if hline { format!("__`{:02}`__", hscore) } else { format!("`{:02}`", hscore) },
            m.home_team, hemoji
        ).as_str());
        out
    })
}
*/

/*
async fn weekly_results_message(_db: &DB, _poolid: &i64, _season: &u16, _week: &i64) -> String {
    //TODO: Bring changes from results.rs
    String::new()
}
*/

async fn reset_emojis(token: &str) {
    let http = serenity::http::Http::new(token);
    let guild = GuildId(
        env::var("GUILD_ID")
            .expect("![Handler] Could not find env var 'GUILD_ID'")
            .parse()
            .expect("![Handler] Could not parse guild_id to int"),
    );

    let emojis: Vec<_> = guild
        .emojis(&http)
        .await
        .expect("![Handler] Could not fetch all server emojis");

    let names = list_emoji_names();
    let filtered: Vec<_> = emojis.iter().filter(|&e| names.contains(&e.name.as_str())).collect();

    for e in &filtered {
        match guild.delete_emoji(&http, e.id).await {
            Ok(_) => println!("[SYNC-EMOJIS] Successfully deleted emoji {} -> {}", e.id, e.name),
            Err(err) => println!("[SYNC-EMOJIS] Could not delete emoji {} -> {} : {err}", e.id, e.name),
        }
    }

    let folder = "./web/public/teams";
    let prefix = env::var("EMOJI_PREFIX").expect("![MAIN] Cannot find 'EMOJI_PREFIX' in env");

    for &name in names {
        let path = format!("{folder}/{prefix}{name}.png");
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
    return;
}

#[tokio::main]
async fn main() {
    dotenv().ok(); // Include .env file to environment

    let token = env::var("DISCORD_TOKEN").expect("![MAIN] Cannot find 'DISCORD_TOKEN' in env");

    if env::args().any(|v| v == "--sync-emojis") {
        reset_emojis(&token).await;
        return;
    }

    let guild_id = GuildId(
        env::var("GUILD_ID")
            .expect("![MAIN] Cannot find 'GUILD_ID' in env")
            .parse()
            .expect("![MAIN] Cannot parse 'GUILD_ID'"),
    );
    let intents = GatewayIntents::GUILD_MESSAGES
        | GatewayIntents::DIRECT_MESSAGES
        | GatewayIntents::MESSAGE_CONTENT
        | GatewayIntents::GUILD_EMOJIS_AND_STICKERS;

    let mut client = Client::builder(token, intents)
        .event_handler(Bot {
            database: DB::new().await,
            guild_id,
        })
        .await
        .expect("![MAIN] Could not create client");

    if let Err(reason) = client.start().await {
        println!("![MAIN] Client error : {:?}", reason);
    }
}
