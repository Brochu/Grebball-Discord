use std::env;

use anyhow::{bail, Context, Result};
use sqlx::{FromRow, Row};
use sqlx::sqlite::{SqlitePool, SqliteRow};

// 4 division winners and 3 wildcards per conference.
const CAPSULE_ROWS: usize = 14;

pub struct DB {
    pool: SqlitePool,
}

#[derive(Debug, FromRow)]
pub struct Pooler {
    pub id: i64,
    pub name: String,
    pub favteam: Option<String>,
    pub repicks: i32,
    pub avatar: Option<String>,
}

#[derive(Debug)]
pub struct MatchPick {
    pub matchid: String,
    pub team: String,
    pub pick_count: i32,
}

#[derive(Debug)]
pub struct WeekPicks {
    pub pickid: Option<i64>,
    pub poolerid: i64,
    pub name: String,
    pub picks: Vec<MatchPick>,
    pub featpick: Option<u32>,
    pub cached: Option<u32>,
    pub featcached: Option<u32>,
}

#[derive(Debug, FromRow)]
pub struct WeekFeature {
    pub week: i64,
    pub feattype: i32,
    pub target: i32,
    pub matchid: String,
}

#[derive(Debug)]
pub struct SeasonWeek {
    pub week: i64,
    pub feature: Option<WeekFeature>,
    pub picks: Vec<WeekPicks>,
}

#[derive(Debug, Default)]
pub struct CapsulePicks {
    pub poolerid: i64,
    pub name: String,

    pub nfc_wins: [String; 4],
    pub nfc_wins_counts: [i32; 4],
    pub nfc_wildcards: [String; 3],

    pub afc_wins: [String; 4],
    pub afc_wins_counts: [i32; 4],
    pub afc_wildcards: [String; 3],
}

impl DB {
    /// Opens the database at `DATABASE_URL`. Aborts if it is missing or can't be opened.
    pub async fn init() -> DB {
        let db_url = env::var("DATABASE_URL").expect("![MAIN] Cannot find 'DATABASE_URL' in env");
        let pool = SqlitePool::connect(&db_url)
            .await
            .expect("![MAIN] Could not open the database");

        DB { pool }
    }

    /// Returns the access level of a Discord user, 0 if the user is unknown or has none.
    pub async fn fetch_access_level(&self, discordid: i64) -> Result<i64> {
        let access: Option<i64> = sqlx::query_scalar("SELECT COALESCE(access, 0) FROM users WHERE discordid = ?")
            .bind(discordid)
            .fetch_optional(&self.pool)
            .await
            .context("fetching access level")?;

        Ok(access.unwrap_or(0))
    }

    /// Returns the pooler linked to a Discord user, `None` if the user isn't in a pool.
    pub async fn fetch_pooler(&self, discordid: i64) -> Result<Option<Pooler>> {
        sqlx::query_as(
            "
            SELECT p.id, p.name, p.favteam, p.repicks, u.avatar
            FROM poolers AS p
            JOIN users AS u ON u.id = p.userid
            WHERE u.discordid = ?
            ",
        )
        .bind(discordid)
        .fetch_optional(&self.pool)
        .await
        .context("fetching pooler")
    }

    /// Returns one entry per pooler of the pool for a week, ordered by pooler id.
    /// Poolers who haven't submitted have no `pickid` and empty `picks`.
    pub async fn fetch_picks(&self, poolid: i64, season: u16, week: i64) -> Result<Vec<WeekPicks>> {
        let rows = sqlx::query(
            "
            SELECT pl.id AS poolerid, pl.name,
                   pk.id AS pickid, pk.featurepick, pk.scorecache, pk.featcache,
                   mp.matchid, mp.team,
                   COUNT(*) OVER (PARTITION BY mp.matchid, mp.team) AS pick_count
            FROM poolers AS pl
            LEFT JOIN picks AS pk ON pk.poolerid = pl.id AND pk.season = ? AND pk.week = ?
            LEFT JOIN match_picks AS mp ON mp.pickid = pk.id
            WHERE pl.poolid = ?
            ORDER BY pl.id
            ",
        )
        .bind(season)
        .bind(week)
        .bind(poolid)
        .fetch_all(&self.pool)
        .await
        .context("fetching week picks")?;

        let mut picks = Vec::new();
        for row in &rows {
            push_pick_row(&mut picks, row)?;
        }

        Ok(picks)
    }

    /// Returns a pooler's picks for a week, `None` if they haven't submitted.
    /// Only this pooler's rows are read, so `pick_count` is always 1.
    pub async fn fetch_pick(&self, season: u16, week: i64, poolerid: i64) -> Result<Option<WeekPicks>> {
        let rows = sqlx::query(
            "
            SELECT pl.id AS poolerid, pl.name,
                   pk.id AS pickid, pk.featurepick, pk.scorecache, pk.featcache,
                   mp.matchid, mp.team, 1 AS pick_count
            FROM picks AS pk
            JOIN poolers AS pl ON pl.id = pk.poolerid
            LEFT JOIN match_picks AS mp ON mp.pickid = pk.id
            WHERE pk.season = ? AND pk.week = ? AND pk.poolerid = ?
            ",
        )
        .bind(season)
        .bind(week)
        .bind(poolerid)
        .fetch_all(&self.pool)
        .await
        .context("fetching pooler picks")?;

        let mut picks = Vec::new();
        for row in &rows {
            push_pick_row(&mut picks, row)?;
        }

        Ok(picks.pop())
    }

    /// Returns every week of the season with at least one submission, in order, with its featured match.
    /// Within a week, only poolers who submitted are listed, ordered by pooler id.
    pub async fn fetch_season(&self, poolid: i64, season: u16) -> Result<Vec<SeasonWeek>> {
        let mut features: Vec<WeekFeature> = sqlx::query_as(
            "
            SELECT week, type AS feattype, target, match AS matchid FROM features
            WHERE season = ?
            ",
        )
        .bind(season)
        .fetch_all(&self.pool)
        .await
        .context("fetching season features")?;

        let rows = sqlx::query(
            "
            SELECT pl.id AS poolerid, pl.name,
                   pk.id AS pickid, pk.week, pk.featurepick, pk.scorecache, pk.featcache,
                   mp.matchid, mp.team,
                   COUNT(*) OVER (PARTITION BY mp.matchid, mp.team) AS pick_count
            FROM picks AS pk
            JOIN poolers AS pl ON pl.id = pk.poolerid AND pl.poolid = ?
            LEFT JOIN match_picks AS mp ON mp.pickid = pk.id
            WHERE pk.season = ?
            ORDER BY pk.week, pl.id
            ",
        )
        .bind(poolid)
        .bind(season)
        .fetch_all(&self.pool)
        .await
        .context("fetching season picks")?;

        let mut weeks: Vec<SeasonWeek> = Vec::new();
        for row in &rows {
            let week: i64 = row.try_get("week")?;
            if weeks.last().is_none_or(|w| w.week != week) {
                let index = features.iter().position(|f| f.week == week);
                weeks.push(SeasonWeek {
                    week,
                    feature: index.map(|i| features.swap_remove(i)),
                    picks: Vec::new(),
                });
            }
            if let Some(current) = weeks.last_mut() {
                push_pick_row(&mut current.picks, row)?;
            }
        }

        Ok(weeks)
    }

    /// Creates the token that lets a pooler submit picks on the web app, replacing their previous one.
    /// Week 0 is the season's capsule.
    pub async fn issue_pick_token(&self, season: u16, week: i64, poolerid: i64) -> Result<i64> {
        sqlx::query_scalar(
            "
            INSERT INTO pick_tokens (poolerid, token, season, week)
            VALUES (?, random() & 0x7fffffffffffffff, ?, ?)
            ON CONFLICT(poolerid) DO UPDATE SET
                token  = excluded.token,
                season = excluded.season,
                week   = excluded.week
            RETURNING token
            ",
        )
        .bind(poolerid)
        .bind(season)
        .bind(week)
        .fetch_one(&self.pool)
        .await
        .context("issuing pick token")
    }

    /// Saves the final scores of a week's picks. A failure is only logged: the scores get calculated again next time.
    pub async fn cache_results(&self, pickid: i64, score: u32, featscore: u32) {
        let outcome = sqlx::query("UPDATE picks SET scorecache = ?, featcache = ? WHERE id = ?")
            .bind(score)
            .bind(featscore)
            .bind(pickid)
            .execute(&self.pool)
            .await;

        match outcome {
            Ok(r) => println!("[DB] Successful score cache updated: rows affected {}", r.rows_affected()),
            Err(e) => println!("![DB] Could not update score cache: {}", e),
        }
    }

    /// Saves the avatar URL of a Discord user.
    pub async fn update_avatar(&self, discordid: i64, avatar: &str) -> Result<()> {
        sqlx::query("UPDATE users SET avatar = ? WHERE discordid = ?")
            .bind(avatar)
            .bind(discordid)
            .execute(&self.pool)
            .await
            .context("updating avatar")?;

        Ok(())
    }

    /// Saves the favorite team (short name) of a Discord user's pooler.
    pub async fn update_favteam(&self, discordid: i64, team: &str) -> Result<()> {
        sqlx::query("UPDATE poolers SET favteam = ? WHERE userid IN (SELECT id FROM users WHERE discordid = ?)")
            .bind(team)
            .bind(discordid)
            .execute(&self.pool)
            .await
            .context("updating favorite team")?;

        Ok(())
    }

    /// Returns the featured match of a week, `None` if it hasn't been chosen.
    pub async fn fetch_feature(&self, season: u16, week: i64) -> Result<Option<WeekFeature>> {
        sqlx::query_as(
            "
            SELECT week, type AS feattype, target, match AS matchid FROM features
            WHERE season = ? AND week = ?
            ",
        )
        .bind(season)
        .bind(week)
        .fetch_optional(&self.pool)
        .await
        .context("fetching featured match")
    }

    /// Sets the featured match of a week and its over/under target, replacing the previous one.
    pub async fn set_feature(&self, season: u16, week: i64, target: i64, matchid: &str) -> Result<()> {
        let updated = sqlx::query("UPDATE features SET type = 0, target = ?, match = ? WHERE season = ? AND week = ?")
            .bind(target)
            .bind(matchid)
            .bind(season)
            .bind(week)
            .execute(&self.pool)
            .await
            .context("updating featured match")?;

        if updated.rows_affected() == 0 {
            sqlx::query("INSERT INTO features (season, week, type, target, match) VALUES (?, ?, 0, ?, ?)")
                .bind(season)
                .bind(week)
                .bind(target)
                .bind(matchid)
                .execute(&self.pool)
                .await
                .context("inserting featured match")?;
        }

        Ok(())
    }

    /// Returns a pooler's capsule for a season, `None` if they haven't submitted. An incomplete capsule is an error.
    /// Only this pooler's rows are read, so the win counts are always 1.
    pub async fn fetch_pooler_capsule(&self, pooler: &Pooler, season: u16) -> Result<Option<CapsulePicks>> {
        let rows = sqlx::query(
            "
            SELECT type, conference, division, slot, team, 1 AS pick_count
            FROM capsules
            WHERE poolerid = ? AND season = ?
            ",
        )
        .bind(pooler.id)
        .bind(season)
        .fetch_all(&self.pool)
        .await
        .context("fetching pooler capsule")?;

        if rows.is_empty() {
            return Ok(None);
        }
        if rows.len() != CAPSULE_ROWS {
            bail!("pooler {} has {} capsule rows, expected {CAPSULE_ROWS}", pooler.id, rows.len());
        }

        let mut capsule = CapsulePicks {
            poolerid: pooler.id,
            name: pooler.name.clone(),
            ..Default::default()
        };
        for row in &rows {
            populate_capsule(&mut capsule, row)?;
        }

        Ok(Some(capsule))
    }

    /// Returns the submitted capsules of a pool for a season, ordered by pooler id.
    pub async fn fetch_capsule(&self, season: u16, poolid: i64) -> Result<Vec<CapsulePicks>> {
        let rows = sqlx::query(
            "
            SELECT c.poolerid, p.name, c.type, c.conference, c.division, c.slot, c.team,
                   COUNT(*) OVER (PARTITION BY c.type, c.conference, c.division, c.team) AS pick_count
            FROM capsules AS c
            JOIN poolers AS p ON p.id = c.poolerid
            WHERE c.season = ? AND p.poolid = ?
            ORDER BY c.poolerid
            ",
        )
        .bind(season)
        .bind(poolid)
        .fetch_all(&self.pool)
        .await
        .context("fetching pool capsules")?;

        let mut capsules: Vec<CapsulePicks> = Vec::new();
        for row in &rows {
            let poolerid: i64 = row.try_get("poolerid")?;
            if capsules.last().is_none_or(|c| c.poolerid != poolerid) {
                capsules.push(CapsulePicks {
                    poolerid,
                    name: row.try_get("name")?,
                    ..Default::default()
                });
            }
            if let Some(current) = capsules.last_mut() {
                populate_capsule(current, row)?;
            }
        }

        Ok(capsules)
    }
}

/// Returns the pick made for a match, `None` if there isn't one.
pub fn find_pick<'a>(picks: &'a [MatchPick], matchid: &str) -> Option<&'a MatchPick> {
    picks.iter().find(|p| p.matchid == matchid)
}

// Rows of the same pooler must follow each other: a new entry starts whenever the pooler changes.
fn push_pick_row(picks: &mut Vec<WeekPicks>, row: &SqliteRow) -> Result<()> {
    let poolerid: i64 = row.try_get("poolerid")?;
    if picks.last().is_none_or(|p| p.poolerid != poolerid) {
        picks.push(WeekPicks {
            pickid: row.try_get("pickid")?,
            poolerid,
            name: row.try_get("name")?,
            picks: Vec::new(),
            featpick: row.try_get("featurepick")?,
            cached: row.try_get("scorecache")?,
            featcached: row.try_get("featcache")?,
        });
    }

    let matchid: Option<String> = row.try_get("matchid")?;
    if let (Some(matchid), Some(current)) = (matchid, picks.last_mut()) {
        current.picks.push(MatchPick {
            matchid,
            team: row.try_get("team")?,
            pick_count: row.try_get("pick_count")?,
        });
    }

    Ok(())
}

fn populate_capsule(capsule: &mut CapsulePicks, row: &SqliteRow) -> Result<()> {
    let conference: i32 = row.try_get("conference")?;
    let kind: i32 = row.try_get("type")?;
    let index: u32 = row.try_get(if kind == 0 { "division" } else { "slot" })?;
    let i = index as usize;

    let (team, count) = match (conference, kind) {
        (0, 0) => (capsule.nfc_wins.get_mut(i), capsule.nfc_wins_counts.get_mut(i)),
        (0, 1) => (capsule.nfc_wildcards.get_mut(i), None),
        (1, 0) => (capsule.afc_wins.get_mut(i), capsule.afc_wins_counts.get_mut(i)),
        (1, 1) => (capsule.afc_wildcards.get_mut(i), None),
        _ => (None, None),
    };

    let Some(team) = team else {
        bail!("invalid capsule row for pooler {}: conference {conference}, type {kind}, index {i}", capsule.poolerid);
    };
    *team = row.try_get("team")?;
    if let Some(count) = count {
        *count = row.try_get("pick_count")?;
    }

    Ok(())
}
