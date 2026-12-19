use std::env;

use serenity::builder::CreateApplicationCommand;
use serenity::model::application::interaction::InteractionResponseType;
use serenity::model::application::interaction::application_command::ApplicationCommandInteraction;
use serenity::model::prelude::command::{CommandType, CommandOptionType};
use serenity::prelude::*;

use super::{option_str, reply_error};
use library::database::DB;
use library::football::{get_emoji, calc_results, get_week};

pub const ACCESS: i64 = 0;

pub fn register(command: &mut CreateApplicationCommand) -> &mut CreateApplicationCommand {
    command
        .name("resultat")
        .description("Montre les résultats de tous les membres du pool pour une semaine")
        .kind(CommandType::ChatInput)
        .create_option(|opt| {
            opt.name("semaine")
                .kind(CommandOptionType::String)
                .description("La semaine choisie")
                .required(true)
                .add_string_choice("semaine 1", 1)
                .add_string_choice("semaine 2", 2)
                .add_string_choice("semaine 3", 3)
                .add_string_choice("semaine 4", 4)
                .add_string_choice("semaine 5", 5)
                .add_string_choice("semaine 6", 6)
                .add_string_choice("semaine 7", 7)
                .add_string_choice("semaine 8", 8)
                .add_string_choice("semaine 9", 9)
                .add_string_choice("semaine 10", 10)
                .add_string_choice("semaine 11", 11)
                .add_string_choice("semaine 12", 12)
                .add_string_choice("semaine 13", 13)
                .add_string_choice("semaine 14", 14)
                .add_string_choice("semaine 15", 15)
                .add_string_choice("semaine 16", 16)
                .add_string_choice("semaine 17", 17)
                .add_string_choice("semaine 18", 18)
                .add_string_choice("WildCards", 19)
                .add_string_choice("Divisional", 20)
                .add_string_choice("Championship", 21)
                .add_string_choice("Super Bowl", 22)
        })
}

pub async fn run(ctx: Context, command: &ApplicationCommandInteraction, db: &DB) {
    let poolid = env::var("POOL_ID")
        .expect("![results] Could not find env var 'POOL_ID'")
        .parse()
        .expect("![results] Could not parse pool_id to int");
    let season = env::var("CONF_SEASON")
        .expect("[results] Cannot find 'CONF_SEASON' in env")
        .parse::<u16>()
        .expect("[results] Could not parse 'CONF_SEASON' to u16");
    let week = option_str(command, 0)
        .expect("[results] No argument provided")
        .parse::<i64>()
        .expect("[results] Could not parse week arg to u64");

    match db.fetch_picks(poolid, season, week).await {
        Ok(picks) => {
            let matches = match get_week(season, week).await {
                Ok(matches) => matches,
                Err(reason) => {
                    println!("![results] Could not fetch matches : {:?}", reason);
                    reply_error(&ctx, command).await;
                    return;
                },
            };

            let feature = db.fetch_feature(season, week).await.unwrap_or_default();
            let feat_match = feature
                .as_ref()
                .and_then(|f| matches.iter().find(|m| m.id_event == f.matchid));
            let feat_line = if let (Some(feat), Some(feat_match)) = (&feature, feat_match) {
                let aways = feat_match.away_score.unwrap_or_default();
                let homes = feat_match.home_score.unwrap_or_default();

                format!(
                    ":bar_chart: <:{}:{}> {} @ {} <:{}:{}>  -  O/U: {:02}.5  (Total: {})",
                    feat_match.away_team,
                    get_emoji(&feat_match.away_team),
                    aways,
                    homes,
                    feat_match.home_team,
                    get_emoji(&feat_match.home_team),
                    feat.target,
                    aways + homes
                )
            } else {
                format!("")
            };

            if let Err(reason) = command
                .create_interaction_response(&ctx.http, |res| {
                    res.kind(InteractionResponseType::ChannelMessageWithSource)
                        .interaction_response_data(|m| {
                            m.content(format!("### Résultats pour la semaine {}, {}\n{}", week, season, feat_line))
                        })
                })
                .await
            {
                println!("![results] Cannot respond to slash command : {:?}", reason);
            }

            for r in calc_results(week, &matches, &picks, feature.as_ref()).iter() {
                if r.cache {
                    db.cache_results(r.pickid.unwrap(), r.score, r.featscore).await;
                }

                if let Err(message) = command
                    .channel_id
                    .send_message(&ctx.http, |res| {
                        if r.featscore == 0 {
                            res.content(
                                format!("`{:<12} ({:02})  ` {}\n{}\n", r.name, r.score, r.overunder, r.icons).as_str(),
                            )
                        } else {
                            res.content(
                                format!(
                                    "`{:<12} ({:02}+{})` {}\n{}\n",
                                    r.name, r.score, r.featscore, r.overunder, r.icons
                                )
                                .as_str(),
                            )
                        }
                    })
                    .await
                {
                    println!("![results] Cannot respond to slash command : {:?}", message);
                }
            }
        },
        Err(e) => {
            println!(
                "![results] Could not fetch picks for poolid: {}; season: {}, week: {}\nerror: {:#}",
                poolid, season, week, e
            );
        },
    }
}
