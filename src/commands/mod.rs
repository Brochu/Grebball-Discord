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

use serenity::model::application::interaction::application_command::ApplicationCommandInteraction;

/// The string value of the slash command option at `index`, if it has one.
pub fn option_str(command: &ApplicationCommandInteraction, index: usize) -> Option<&str> {
    command.data.options.get(index)?.value.as_ref()?.as_str()
}

/// The integer value of the slash command option at `index`, if it has one.
pub fn option_i64(command: &ApplicationCommandInteraction, index: usize) -> Option<i64> {
    command.data.options.get(index)?.value.as_ref()?.as_i64()
}
