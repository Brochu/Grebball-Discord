pub mod matches;
pub mod picks;
pub mod ping;
pub mod results;
pub mod season;
pub mod stats;
pub mod team;
pub mod blame;
pub mod features;
pub mod capsule;
pub mod eliminatoires;

use serenity::client::Context;
use serenity::model::application::interaction::InteractionResponseType;
use serenity::model::application::interaction::application_command::ApplicationCommandInteraction;

/// The string value of the slash command option at `index`, if it has one.
pub fn option_str(command: &ApplicationCommandInteraction, index: usize) -> Option<&str> {
    command.data.options.get(index)?.value.as_ref()?.as_str()
}

/// The integer value of the slash command option at `index`, if it has one.
pub fn option_i64(command: &ApplicationCommandInteraction, index: usize) -> Option<i64> {
    command.data.options.get(index)?.value.as_ref()?.as_i64()
}

/// Answers a command that has no answer yet with a generic error, shown only to its user.
pub async fn reply_error(ctx: &Context, command: &ApplicationCommandInteraction) {
    let name = &command.data.name;
    let text = format!("Une erreur s'est produite avec la commande `/{name}`.");
    if let Err(reason) = command
        .create_interaction_response(&ctx.http, |res| {
            res.kind(InteractionResponseType::ChannelMessageWithSource)
                .interaction_response_data(|m| m.ephemeral(true).content(text))
        })
        .await
    {
        println!("![{name}] Cannot respond to slash command : {:?}", reason);
    }
}

/// Replaces the "Calcul ..." placeholder of a deferred command with a generic error.
pub async fn edit_error(ctx: &Context, command: &ApplicationCommandInteraction) {
    let name = &command.data.name;
    let text = format!("Une erreur s'est produite avec la commande `/{name}`.");
    if let Err(reason) = command
        .edit_original_interaction_response(&ctx.http, |res| res.content(text))
        .await
    {
        println!("![{name}] Cannot edit interaction response : {:?}", reason);
    }
}
