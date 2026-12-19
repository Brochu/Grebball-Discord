use std::cmp::Reverse;
use std::env;
use std::fmt::Write;
use std::sync::OnceLock;

use anyhow::{bail, Context, Result};
use chrono::{DateTime, NaiveDateTime, TimeDelta, Utc};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serenity::model::id::EmojiId;
use serenity::utils::Emoji;

use crate::database::{CapsulePicks, MatchPick, WeekFeature, WeekPicks, find_pick};

const REGULAR_WEEKS: usize = 18;
const REGULAR_GAMES: u32 = 17;

/// Names of the server emojis the bot uses: every team, then the conferences, wildcards and "no team".
#[rustfmt::skip]
pub const EMOJI_NAMES: [&str; 36] = [
    "ARI", "ATL", "BAL", "BUF", "CAR", "CHI", "CIN", "CLE",
    "DAL", "DEN", "DET", "GB",  "HOU", "IND", "JAX", "KC",
    "LAR", "LAC", "LV",  "MIA", "MIN", "NE",  "NO",  "NYG",
    "NYJ", "PHI", "PIT", "SEA", "SF",  "TB",  "TEN", "WSH",
    "AFC", "NFC", "WildCards", "NA",
];

static EMOJI_IDS: OnceLock<[EmojiId; EMOJI_NAMES.len()]> = OnceLock::new();

pub struct Team {
    pub abbr: &'static str,
    pub espn_id: u32,
    pub name: &'static str,
}

#[rustfmt::skip]
const TEAMS: [Team; 32] = [
    Team { abbr: "ARI", espn_id: 22, name: "Arizona Cardinals" },
    Team { abbr: "ATL", espn_id: 1,  name: "Atlanta Falcons" },
    Team { abbr: "BAL", espn_id: 33, name: "Baltimore Ravens" },
    Team { abbr: "BUF", espn_id: 2,  name: "Buffalo Bills" },
    Team { abbr: "CAR", espn_id: 29, name: "Carolina Panthers" },
    Team { abbr: "CHI", espn_id: 3,  name: "Chicago Bears" },
    Team { abbr: "CIN", espn_id: 4,  name: "Cincinnati Bengals" },
    Team { abbr: "CLE", espn_id: 5,  name: "Cleveland Browns" },
    Team { abbr: "DAL", espn_id: 6,  name: "Dallas Cowboys" },
    Team { abbr: "DEN", espn_id: 7,  name: "Denver Broncos" },
    Team { abbr: "DET", espn_id: 8,  name: "Detroit Lions" },
    Team { abbr: "GB",  espn_id: 9,  name: "Green Bay Packers" },
    Team { abbr: "HOU", espn_id: 34, name: "Houston Texans" },
    Team { abbr: "IND", espn_id: 11, name: "Indianapolis Colts" },
    Team { abbr: "JAX", espn_id: 30, name: "Jacksonville Jaguars" },
    Team { abbr: "KC",  espn_id: 12, name: "Kansas City Chiefs" },
    Team { abbr: "LAR", espn_id: 14, name: "Los Angeles Rams" },
    Team { abbr: "LAC", espn_id: 24, name: "Los Angeles Chargers" },
    Team { abbr: "LV",  espn_id: 13, name: "Las Vegas Raiders" },
    Team { abbr: "MIA", espn_id: 15, name: "Miami Dolphins" },
    Team { abbr: "MIN", espn_id: 16, name: "Minnesota Vikings" },
    Team { abbr: "NE",  espn_id: 17, name: "New England Patriots" },
    Team { abbr: "NO",  espn_id: 18, name: "New Orleans Saints" },
    Team { abbr: "NYG", espn_id: 19, name: "New York Giants" },
    Team { abbr: "NYJ", espn_id: 20, name: "New York Jets" },
    Team { abbr: "PHI", espn_id: 21, name: "Philadelphia Eagles" },
    Team { abbr: "PIT", espn_id: 23, name: "Pittsburgh Steelers" },
    Team { abbr: "SEA", espn_id: 26, name: "Seattle Seahawks" },
    Team { abbr: "SF",  espn_id: 25, name: "San Francisco 49ers" },
    Team { abbr: "TB",  espn_id: 27, name: "Tampa Bay Buccaneers" },
    Team { abbr: "TEN", espn_id: 10, name: "Tennessee Titans" },
    Team { abbr: "WSH", espn_id: 28, name: "Washington Commanders" },
];

struct Espn {
    client: reqwest::Client,
    scoreboard_url: String,
    standings_url: String,
    teams_url: Option<String>,
}

static ESPN: OnceLock<Espn> = OnceLock::new();

#[derive(Debug)]
pub struct Match {
    pub id_event: String,
    pub away_team: String,
    pub home_team: String,
    pub away_score: Option<u32>,
    pub home_score: Option<u32>,
    pub date: DateTime<Utc>,
}

#[derive(Debug)]
pub enum BlameResult {
    Bye,
    NoChoice,
    Tied,
    Win,
    WinUnique,
    Loss,
    LossUnique,
}

#[derive(Debug)]
pub struct PickResults {
    pub pickid: Option<i64>,
    pub poolerid: i64,
    pub name: String,
    pub score: u32,
    pub featscore: u32,
    pub icons: String,
    pub overunder: &'static str,
    pub cache: bool,
}

/// The playoff seeding. Spots ESPN hasn't seeded yet are empty strings.
#[derive(Debug, Default)]
pub struct PlayoffPicture {
    pub afc_winners: [String; 4],
    pub nfc_winners: [String; 4],
    pub afc_wildcards: [String; 3],
    pub nfc_wildcards: [String; 3],
    pub reg_season_over: bool,
}

#[derive(Debug)]
pub struct CapsuleResults {
    pub poolerid: i64,
    pub name: String,
    pub score: u32,
    pub icons: String,
}

#[derive(Deserialize)]
struct EspnSchedule {
    events: Vec<EspnEvent>,
}

#[derive(Deserialize)]
struct EspnEvent {
    id: String,
    week: EspnWeek,
    competitions: [EspnCompetition; 1],
}

#[derive(Deserialize)]
struct EspnWeek {
    number: usize,
}

#[derive(Deserialize)]
struct EspnCompetition {
    date: String,
    // Home team first.
    competitors: [EspnCompetitor; 2],
}

#[derive(Deserialize)]
struct EspnCompetitor {
    team: EspnTeam,
    score: Option<EspnScore>,
}

// The scoreboard gives the score as text, a team's schedule as an object.
#[derive(Deserialize)]
#[serde(untagged)]
enum EspnScore {
    Text(String),
    #[serde(rename_all = "camelCase")]
    Object {
        display_value: String,
    },
}

#[derive(Deserialize)]
struct EspnTeam {
    abbreviation: String,
}

#[derive(Deserialize)]
struct EspnStandings {
    children: Vec<EspnConference>,
}

#[derive(Deserialize)]
struct EspnConference {
    abbreviation: String,
    children: Vec<EspnDivision>,
}

#[derive(Deserialize)]
struct EspnDivision {
    abbreviation: String,
    standings: EspnDivisionStandings,
}

#[derive(Deserialize)]
struct EspnDivisionStandings {
    entries: Option<Vec<EspnStandingsEntry>>,
}

#[derive(Deserialize)]
struct EspnStandingsEntry {
    team: EspnTeam,
    stats: Vec<EspnStat>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EspnStat {
    name: String,
    display_value: String,
}

/// Reads the ESPN settings. Call once at startup, before any other function here that reaches ESPN.
/// Aborts if `DATA_URL` or `STANDINGS_URL` is missing; `BLAME_URL` is optional.
pub fn init() {
    // ESPN sits behind Akamai, which 403s any request whose User-Agent it doesn't
    // recognize -- and reqwest sends none at all by default.
    let user_agent = concat!(
        env!("CARGO_PKG_NAME"),
        "/",
        env!("CARGO_PKG_VERSION"),
        " (+https://github.com/Brochu/Grebball-Discord)"
    );
    let client = reqwest::Client::builder()
        .user_agent(user_agent)
        .build()
        .expect("![Football] Could not build HTTP client");

    let _ = ESPN.set(Espn {
        client,
        scoreboard_url: env::var("DATA_URL").expect("![Football] Could not find 'DATA_URL' env var"),
        standings_url: env::var("STANDINGS_URL").expect("![Football] Could not find 'STANDINGS_URL' env var"),
        teams_url: env::var("BLAME_URL").ok(),
    });
}

/// Remembers the server's ids for the emojis in `EMOJI_NAMES`. Only the first call has an effect.
pub fn sync_emojis(emojis: &[Emoji]) {
    let missing = emojis.iter().find(|e| e.name == "NA").map_or(EmojiId(0), |e| e.id);

    let mut ids = [missing; EMOJI_NAMES.len()];
    for emoji in emojis {
        if let Some(i) = EMOJI_NAMES.iter().position(|&name| name == emoji.name) {
            ids[i] = emoji.id;
        }
    }
    let _ = EMOJI_IDS.set(ids);
}

/// Returns the emoji for a name in `EMOJI_NAMES`, or the "NA" one if the name is unknown or the server lacks it.
/// The id is 0 while the server's emojis are unknown.
pub fn get_emoji(name: &str) -> EmojiId {
    let Some(ids) = EMOJI_IDS.get() else {
        return EmojiId(0);
    };
    let index = EMOJI_NAMES.iter().position(|&n| n == name);
    ids[index.unwrap_or(EMOJI_NAMES.len() - 1)]
}

fn push_emoji(out: &mut String, name: &str) {
    let _ = write!(out, "<:{}:{}>", name, get_emoji(name));
}

/// Returns the team with the given abbreviation, as ESPN writes it.
pub fn find_team(abbr: &str) -> Option<&'static Team> {
    TEAMS.iter().find(|t| t.abbr == abbr)
}

async fn fetch_json<T: DeserializeOwned>(espn: &Espn, url: &str) -> Result<T> {
    let response = espn.client.get(url).send().await.context("sending ESPN request")?;
    let response = response.error_for_status().context("ESPN refused the request")?;
    response.json().await.context("reading ESPN response")
}

fn read_score(score: Option<EspnScore>) -> Option<u32> {
    match score? {
        EspnScore::Text(text) => text.parse().ok(),
        EspnScore::Object { display_value } => display_value.parse().ok(),
    }
}

fn read_match(event: EspnEvent) -> Result<Match> {
    let [game] = event.competitions;
    let [home, away] = game.competitors;
    let date = NaiveDateTime::parse_from_str(&game.date, "%Y-%m-%dT%H:%MZ")
        .with_context(|| format!("reading date '{}' of match {}", game.date, event.id))?;

    Ok(Match {
        id_event: event.id,
        away_team: away.team.abbreviation,
        home_team: home.team.abbreviation,
        away_score: read_score(away.score),
        home_score: read_score(home.score),
        date: date.and_utc(),
    })
}

/// Returns the matches of a pool week: 1 to 18 for the regular season, then 19 to 22 for the playoff rounds.
pub async fn get_week(season: u16, week: i64) -> Result<Vec<Match>> {
    // ESPN's playoff week 4 is the Pro Bowl.
    let (season_type, espn_week) = match week {
        19 => (3, 1),
        20 => (3, 2),
        21 => (3, 3),
        22 => (3, 5),
        _ => (2, week),
    };

    let espn = ESPN.get().expect("![Football] init() was not called");
    let url = format!("{}?dates={season}&seasontype={season_type}&week={espn_week}", espn.scoreboard_url);
    let schedule: EspnSchedule = fetch_json(espn, &url).await?;

    let mut matches = Vec::with_capacity(schedule.events.len());
    for event in schedule.events {
        matches.push(read_match(event)?);
    }
    Ok(matches)
}

/// Returns a team's regular season, one entry per week, `None` for its bye week.
pub async fn get_schedule(season: u16, team: &Team) -> Result<[Option<Match>; REGULAR_WEEKS]> {
    let espn = ESPN.get().expect("![Football] init() was not called");
    let teams_url = espn.teams_url.as_ref().context("'BLAME_URL' is not set")?;
    let url = format!("{teams_url}/{}/schedule?season={season}", team.espn_id);
    let schedule: EspnSchedule = fetch_json(espn, &url).await?;

    let mut weeks = [const { None }; REGULAR_WEEKS];
    for event in schedule.events {
        let number = event.week.number;
        let Some(week) = weeks.get_mut(number.wrapping_sub(1)) else {
            bail!("match {} is in week {number}, outside the regular season", event.id);
        };
        *week = Some(read_match(event)?);
    }
    Ok(weeks)
}

/// Says how a pooler's picks did in each of a team's matches.
/// `matches` and `pooler_picks` both hold one entry per week, starting at week 1.
pub fn calc_blame(matches: &[Option<Match>], pooler_picks: &[WeekPicks], team: &str) -> Vec<BlameResult> {
    let mut outcomes = Vec::with_capacity(matches.len());

    for (i, week_match) in matches.iter().enumerate() {
        let Some(m) = week_match else {
            outcomes.push(BlameResult::Bye);
            continue;
        };
        let Some(pooler) = pooler_picks.get(i) else {
            outcomes.push(BlameResult::NoChoice);
            continue;
        };
        if m.away_score == m.home_score {
            outcomes.push(BlameResult::Tied);
            continue;
        }

        let away_won = m.away_score > m.home_score;
        let won = away_won == (m.away_team == team);
        let pick = find_pick(&pooler.picks, &m.id_event);
        let picked = pick.is_some_and(|p| p.team == team);
        let unique = pick.is_some_and(|p| p.pick_count == 1);

        outcomes.push(match (won == picked, unique) {
            (true, true) => BlameResult::WinUnique,
            (true, false) => BlameResult::Win,
            (false, true) => BlameResult::LossUnique,
            (false, false) => BlameResult::Loss,
        });
    }

    outcomes
}

/// Scores every pooler's picks for a week, best total first. Scores already cached are used as is.
/// `cache` is set on results that are final and not cached yet.
pub fn calc_results(
    week: i64,
    matches: &[Match],
    picks: &[WeekPicks],
    feature: Option<&WeekFeature>,
) -> Vec<PickResults> {
    let feat_match = feature.and_then(|f| matches.iter().find(|m| m.id_event == f.matchid));

    // A cached score is never computed again, so an answer with matches missing can't count as final.
    let has_all_matches = !matches.is_empty() && feature.is_some() == feat_match.is_some();
    let cutoff = Utc::now() - TimeDelta::hours(8);
    let week_complete = has_all_matches && matches.iter().all(|m| m.date < cutoff);

    let mut over = None;
    if let (Some(f), Some(m)) = (feature, feat_match) {
        if let (Some(away), Some(home)) = (m.away_score, m.home_score) {
            let total = i64::from(away) + i64::from(home);
            if total > 0 {
                over = Some(total > i64::from(f.target));
            }
        }
    }

    let mut results = Vec::with_capacity(picks.len());
    for pick in picks {
        let (picked_over, overunder) = match pick.featpick {
            Some(0) => (Some(false), ":chart_with_downwards_trend:"),
            Some(1) => (Some(true), ":chart_with_upwards_trend:"),
            _ => (None, ""),
        };
        let feat_points = if over.is_some() && picked_over == over { 3 } else { 0 };

        let mut icons = String::new();
        if pick.pickid.is_some() {
            for m in matches {
                push_emoji(&mut icons, find_pick(&pick.picks, &m.id_event).map_or("NA", |p| &p.team));
            }
        }

        results.push(PickResults {
            pickid: pick.pickid,
            poolerid: pick.poolerid,
            name: pick.name.clone(),
            score: pick.cached.unwrap_or_else(|| score_week(week, matches, &pick.picks)),
            featscore: pick.featcached.unwrap_or(feat_points),
            icons,
            overunder,
            cache: week_complete && pick.pickid.is_some() && pick.cached.is_none(),
        });
    }

    results.sort_unstable_by_key(|r| Reverse(r.score + r.featscore));
    results
}

fn score_week(week: i64, matches: &[Match], picks: &[MatchPick]) -> u32 {
    let win_points = match week {
        19 => 4,
        20 => 6,
        21 => 8,
        22 => 10,
        _ => 2,
    };

    let mut total = 0;
    for m in matches {
        let Some(pick) = find_pick(picks, &m.id_event) else {
            continue;
        };
        let (Some(away), Some(home)) = (m.away_score, m.home_score) else {
            continue;
        };

        if away == home {
            // ESPN shows 0-0 for a match that hasn't started.
            if away > 0 {
                total += 1;
            }
            continue;
        }

        let winner = if away > home { &m.away_team } else { &m.home_team };
        if pick.team == *winner {
            total += win_points;
            if pick.pick_count == 1 {
                total += 2;
            }
        }
    }
    total
}

/// Returns the current playoff seeding of a season.
pub async fn get_playoff_picture(season: u16) -> Result<PlayoffPicture> {
    let espn = ESPN.get().expect("![Football] init() was not called");
    let url = format!("{}?season={season}&type=0&level=3", espn.standings_url);
    let standings: EspnStandings = fetch_json(espn, &url).await?;

    let mut picture = PlayoffPicture::default();
    let mut games_left = false;

    for conference in standings.children {
        let (winners, wildcards) = match conference.abbreviation.as_str() {
            "AFC" => (&mut picture.afc_winners, &mut picture.afc_wildcards),
            "NFC" => (&mut picture.nfc_winners, &mut picture.nfc_wildcards),
            other => bail!("unknown conference '{other}' in ESPN standings"),
        };

        for division in conference.children {
            // Same order as the `division` column of the capsules table, written by the web app.
            let div = match division.abbreviation.as_str() {
                "NORTH" => 0,
                "SOUTH" => 1,
                "EAST" => 2,
                "WEST" => 3,
                other => bail!("unknown division '{other}' in ESPN standings"),
            };

            for entry in division.standings.entries.unwrap_or_default() {
                let mut games = 0;
                let mut seed = 0;
                for stat in &entry.stats {
                    match stat.name.as_str() {
                        "wins" | "losses" | "ties" => games += stat.display_value.parse().unwrap_or(0),
                        "playoffSeed" => seed = stat.display_value.parse().unwrap_or(0),
                        _ => {},
                    }
                }

                games_left |= games < REGULAR_GAMES;
                match seed {
                    1..=4 => winners[div] = entry.team.abbreviation,
                    5..=7 => wildcards[seed - 5] = entry.team.abbreviation,
                    _ => {},
                }
            }
        }
    }

    let winners_known = picture
        .afc_winners
        .iter()
        .chain(&picture.nfc_winners)
        .all(|t| !t.is_empty());
    let wildcards_known = picture
        .afc_wildcards
        .iter()
        .chain(&picture.nfc_wildcards)
        .all(|t| !t.is_empty());
    picture.reg_season_over = !games_left && winners_known && wildcards_known;
    Ok(picture)
}

/// Scores every capsule against the playoff picture, best score first.
pub fn calc_playoff_picture(picture: &PlayoffPicture, capsules: &[CapsulePicks]) -> Vec<CapsuleResults> {
    let mut results = Vec::with_capacity(capsules.len());

    for capsule in capsules {
        let score = score_winners(&capsule.afc_wins, &capsule.afc_wins_counts, &picture.afc_winners)
            + score_winners(&capsule.nfc_wins, &capsule.nfc_wins_counts, &picture.nfc_winners)
            + score_wildcards(&capsule.afc_wildcards, &picture.afc_wildcards)
            + score_wildcards(&capsule.nfc_wildcards, &picture.nfc_wildcards);

        results.push(CapsuleResults {
            poolerid: capsule.poolerid,
            name: capsule.name.clone(),
            score,
            icons: format_bracket(&capsule.afc_wins, &capsule.afc_wildcards, &capsule.nfc_wins, &capsule.nfc_wildcards),
        });
    }

    results.sort_unstable_by_key(|r| Reverse(r.score));
    results
}

fn score_winners(picks: &[String; 4], pick_counts: &[i32; 4], winners: &[String; 4]) -> u32 {
    let mut score = 0;
    for i in 0..4 {
        if !picks[i].is_empty() && picks[i] == winners[i] {
            score += if pick_counts[i] == 1 { 4 } else { 2 };
        }
    }
    score
}

fn score_wildcards(picks: &[String; 3], wildcards: &[String; 3]) -> u32 {
    let mut score = 0;
    for team in picks {
        if !team.is_empty() && wildcards.contains(team) {
            score += 1;
        }
    }
    score
}

/// Writes the playoff picture as a row of emojis, laid out like the `icons` of `calc_playoff_picture`.
pub fn format_playoff_picture(picture: &PlayoffPicture) -> String {
    format_bracket(&picture.afc_winners, &picture.afc_wildcards, &picture.nfc_winners, &picture.nfc_wildcards)
}

fn format_bracket(
    afc_winners: &[String; 4],
    afc_wildcards: &[String; 3],
    nfc_winners: &[String; 4],
    nfc_wildcards: &[String; 3],
) -> String {
    let mut out = String::new();
    push_emoji(&mut out, "AFC");
    push_teams(&mut out, afc_winners);
    out.push_str("     ");
    push_emoji(&mut out, "WildCards");
    push_teams(&mut out, afc_wildcards);
    out.push_str("   -   ");
    push_emoji(&mut out, "NFC");
    push_teams(&mut out, nfc_winners);
    out.push_str("     ");
    push_emoji(&mut out, "WildCards");
    push_teams(&mut out, nfc_wildcards);
    out
}

fn push_teams(out: &mut String, teams: &[String]) {
    out.push(' ');
    for team in teams {
        push_emoji(out, if team.is_empty() { "NA" } else { team });
    }
}
