//! Deterministic 100% synthetic CC0 7-table European-Soccer schema and generator.
//!
//! Compact 7-table relational schema modeled on `databricks-data-science` (`Country`, `League`,
//! `Team`, `Team_Attributes`, `Player`, `Player_Attributes`, `Match`) across 11 leagues
//! and 8 seasons (`2008/2009`..`2015/2016`), using compact integer columns (`season_idx`,
//! `day_index`, `birth_year`) and entirely synthetic CC0 club and player identifiers with zero
//! third-party data or network dependencies. `schema_summary` reports the 7 core join FKs shown
//! in the ERD (omitting the helper links `TeamRow.league_id` and `PlayerRow.team_api_id`).

use crate::rng::SplitMix64;

/// Default deterministic seed shared across C1–C6 simulations.
pub const DEFAULT_SEED: u64 = 1208;

/// Eight seasons matching the European Soccer database span.
pub const SEASONS: [&str; 8] = [
    "2008/2009",
    "2009/2010",
    "2010/2011",
    "2011/2012",
    "2012/2013",
    "2013/2014",
    "2014/2015",
    "2015/2016",
];

/// Static specification of the 11 synthetic European-style leagues and country coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeagueSpec {
    pub id: u16,
    pub country: &'static str,
    pub code: &'static str,
    pub league_name: &'static str,
    pub lat_deg: f32,
    pub lon_deg: f32,
    pub team_count: u8,
    pub scoring_bias: f64,
}

/// 11 European countries / leagues with realistic uneven team counts (10..=20).
pub const LEAGUE_SPECS: [LeagueSpec; 11] = [
    LeagueSpec {
        id: 1,
        country: "England",
        code: "ENG",
        league_name: "England Premier Division",
        lat_deg: 52.8,
        lon_deg: -1.5,
        team_count: 20,
        scoring_bias: 0.08,
    },
    LeagueSpec {
        id: 2,
        country: "Spain",
        code: "ESP",
        league_name: "Spain Primera Division",
        lat_deg: 40.4,
        lon_deg: -3.7,
        team_count: 20,
        scoring_bias: 0.10,
    },
    LeagueSpec {
        id: 3,
        country: "Italy",
        code: "ITA",
        league_name: "Italy Serie Uno",
        lat_deg: 42.8,
        lon_deg: 12.6,
        team_count: 20,
        scoring_bias: -0.04,
    },
    LeagueSpec {
        id: 4,
        country: "France",
        code: "FRA",
        league_name: "France Ligue Premiere",
        lat_deg: 46.8,
        lon_deg: 2.3,
        team_count: 20,
        scoring_bias: -0.08,
    },
    LeagueSpec {
        id: 5,
        country: "Germany",
        code: "GER",
        league_name: "Germany Federal Liga",
        lat_deg: 51.2,
        lon_deg: 10.4,
        team_count: 18,
        scoring_bias: 0.16,
    },
    LeagueSpec {
        id: 6,
        country: "Netherlands",
        code: "NED",
        league_name: "Netherlands Honor Division",
        lat_deg: 52.2,
        lon_deg: 5.3,
        team_count: 18,
        scoring_bias: 0.22,
    },
    LeagueSpec {
        id: 7,
        country: "Portugal",
        code: "POR",
        league_name: "Portugal Primeira",
        lat_deg: 39.5,
        lon_deg: -8.0,
        team_count: 16,
        scoring_bias: -0.02,
    },
    LeagueSpec {
        id: 8,
        country: "Belgium",
        code: "BEL",
        league_name: "Belgium Pro Division",
        lat_deg: 50.8,
        lon_deg: 4.4,
        team_count: 16,
        scoring_bias: 0.06,
    },
    LeagueSpec {
        id: 9,
        country: "Poland",
        code: "POL",
        league_name: "Poland Ekstra Division",
        lat_deg: 52.1,
        lon_deg: 19.4,
        team_count: 16,
        scoring_bias: -0.06,
    },
    LeagueSpec {
        id: 10,
        country: "Scotland",
        code: "SCO",
        league_name: "Scotland Highland Premier",
        lat_deg: 56.5,
        lon_deg: -4.2,
        team_count: 12,
        scoring_bias: 0.04,
    },
    LeagueSpec {
        id: 11,
        country: "Switzerland",
        code: "SUI",
        league_name: "Switzerland Alpine League",
        lat_deg: 46.8,
        lon_deg: 8.2,
        team_count: 10,
        scoring_bias: 0.12,
    },
];

const CLUB_PREFIXES: [&str; 10] = [
    "North", "South", "Real", "United", "Metro", "Athletic", "Harbor", "Alpine", "Crown", "River",
];
const CLUB_SUFFIXES: [&str; 11] = [
    "FC",
    "City",
    "Rovers",
    "Sporting",
    "SC",
    "Albion",
    "Wanderers",
    "Union",
    "Dynamo",
    "Club",
    "Town",
];

/// Table 1: `Country` (`id`, `name`, plus geographic coords for globe visualization).
#[derive(Clone, Debug, PartialEq)]
pub struct CountryRow {
    pub id: u16,
    pub name: &'static str,
    pub code: &'static str,
    pub lat_deg: f32,
    pub lon_deg: f32,
}

/// Table 2: `League` (`id`, `country_id`, `name`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeagueRow {
    pub id: u16,
    pub country_id: u16,
    pub name: &'static str,
    pub code: &'static str,
    pub team_count: u8,
}

/// Table 3: `Team` (`id`, `team_api_id`, `league_id`, `team_long_name`, `team_short_name`).
#[derive(Clone, Debug, PartialEq)]
pub struct TeamRow {
    pub id: u32,
    pub team_api_id: u32,
    pub league_id: u16,
    pub team_long_name: String,
    pub team_short_name: String,
    pub strength: f32,
}

/// Table 4: `Team_Attributes` (`id`, `team_api_id`, `season_idx`, `build_up_play_speed`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamAttributesRow {
    pub id: u32,
    pub team_api_id: u32,
    pub season_idx: u8,
    pub build_up_play_speed: u8,
}

/// Table 5: `Player` (`id`, `player_api_id`, `team_api_id`, `player_name`, `birth_year`, `height_cm`, `weight_kg`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerRow {
    pub id: u32,
    pub player_api_id: u32,
    pub team_api_id: u32,
    pub player_name: String,
    pub birth_year: u16,
    pub height_cm: u16,
    pub weight_kg: u8,
}

/// Table 6: `Player_Attributes` (`id`, `player_api_id`, `season_idx`, `overall_rating`, `potential`, skills).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerAttributesRow {
    pub id: u32,
    pub player_api_id: u32,
    pub season_idx: u8,
    pub overall_rating: u8,
    pub potential: u8,
    pub finishing: u8,
    pub short_passing: u8,
    pub dribbling: u8,
    pub ball_control: u8,
    pub stamina: Option<u8>,
}

/// Table 7: `Match` (`id`, `country_id`, `league_id`, `season_idx`, `stage`, `day_index`, `match_api_id`, teams, goals).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchRow {
    pub id: u32,
    pub country_id: u16,
    pub league_id: u16,
    pub season_idx: u8,
    pub stage: u8,
    pub day_index: u16,
    pub match_api_id: u32,
    pub home_team_api_id: u32,
    pub away_team_api_id: u32,
    pub home_team_goal: u8,
    pub away_team_goal: u8,
}

/// Complete in-memory 7-table synthetic CC0 European Soccer database.
#[derive(Clone, Debug)]
pub struct SoccerDb {
    pub seed: u64,
    pub countries: Vec<CountryRow>,
    pub leagues: Vec<LeagueRow>,
    pub teams: Vec<TeamRow>,
    pub team_attributes: Vec<TeamAttributesRow>,
    pub players: Vec<PlayerRow>,
    pub player_attributes: Vec<PlayerAttributesRow>,
    pub matches: Vec<MatchRow>,
}

/// Circle-method round-robin pairs for one half-season of an even number of teams.
fn round_robin_pairs(team_ids: &[u32]) -> Vec<Vec<(u32, u32)>> {
    let n = team_ids.len();
    let mut ring = team_ids.to_vec();
    let mut rounds = Vec::with_capacity(n.saturating_sub(1));
    for r in 0..n.saturating_sub(1) {
        let mut pairs = Vec::with_capacity(n / 2);
        for i in 0..(n / 2) {
            let a = ring[i];
            let b = ring[n - 1 - i];
            if (r + i) % 2 == 0 {
                pairs.push((a, b));
            } else {
                pairs.push((b, a));
            }
        }
        rounds.push(pairs);
        let last = ring[n - 1];
        for j in (2..n).rev() {
            ring[j] = ring[j - 1];
        }
        ring[1] = last;
    }
    rounds
}

fn push_u32_ascii(out: &mut String, mut n: u32) {
    if n == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 10];
    let mut len = 0usize;
    while n > 0 {
        buf[len] = b'0' + (n % 10) as u8;
        n /= 10;
        len += 1;
    }
    while len > 0 {
        len -= 1;
        out.push(char::from(buf[len]));
    }
}

/// Build a 5-character `CCC##` team short code (`3-letter country code + 2-digit team index`,
/// e.g., `ENG01`, `POR01`, `POL01`).
fn make_short_name(code: &str, idx1: usize) -> String {
    let mut s = String::with_capacity(5);
    s.push_str(code);
    s.push(char::from(b'0' + ((idx1 / 10) % 10) as u8));
    s.push(char::from(b'0' + (idx1 % 10) as u8));
    s
}

fn generate_league_teams(
    spec: LeagueSpec,
    next_team_id: &mut u32,
    rng: &mut SplitMix64,
) -> Vec<TeamRow> {
    let mut out = Vec::with_capacity(usize::from(spec.team_count));
    for idx in 0..usize::from(spec.team_count) {
        *next_team_id += 1;
        let id = *next_team_id;
        let team_api_id = u32::from(spec.id) * 1000 + (idx as u32) + 1;
        let pref = CLUB_PREFIXES[(idx + usize::from(spec.id)) % CLUB_PREFIXES.len()];
        let suff = CLUB_SUFFIXES[(idx * 3 + usize::from(spec.id)) % CLUB_SUFFIXES.len()];
        let mut long_name = String::with_capacity(24);
        long_name.push_str(spec.code);
        long_name.push(' ');
        long_name.push_str(pref);
        long_name.push(' ');
        long_name.push_str(suff);
        let short_name = make_short_name(spec.code, idx + 1);
        let rank_tier = 1.0 - (idx as f32) / (f32::from(spec.team_count) + 1.0);
        let jitter = (rng.next_f32() - 0.5) * 0.25;
        let strength = (0.35 + 0.65 * rank_tier + jitter).clamp(0.15, 1.15);
        out.push(TeamRow {
            id,
            team_api_id,
            league_id: spec.id,
            team_long_name: long_name,
            team_short_name: short_name,
            strength,
        });
    }
    out
}

fn populate_squad_and_attrs(
    team: &TeamRow,
    rng: &mut SplitMix64,
    players: &mut Vec<PlayerRow>,
    player_attrs: &mut Vec<PlayerAttributesRow>,
) {
    let squad_size = 14usize;
    let base_rating = (56.0 + team.strength * 24.0) as i32;
    for slot in 0..squad_size {
        let pid = (players.len() as u32) + 1;
        let player_api_id = team.team_api_id * 100 + (slot as u32) + 1;
        let mut pname = String::from("Player ");
        push_u32_ascii(&mut pname, player_api_id);
        players.push(PlayerRow {
            id: pid,
            player_api_id,
            team_api_id: team.team_api_id,
            player_name: pname,
            birth_year: 1982 + (rng.next_usize(15) as u16),
            height_cm: 168 + (rng.next_usize(26) as u16),
            weight_kg: 64 + (rng.next_usize(26) as u8),
        });
        for snap in 0..3u8 {
            let aid = (player_attrs.len() as u32) + 1;
            let delta = (rng.next_usize(15) as i32) - 7 + i32::from(snap);
            let overall = (base_rating + delta).clamp(48, 92) as u8;
            let potential = (overall + (rng.next_usize(7) as u8)).min(95);
            let stamina = if aid.is_multiple_of(53) {
                None
            } else {
                Some(((i32::from(overall) + (rng.next_usize(13) as i32) - 6).clamp(40, 96)) as u8)
            };
            player_attrs.push(PlayerAttributesRow {
                id: aid,
                player_api_id,
                season_idx: snap * 3,
                overall_rating: overall,
                potential,
                finishing: (i32::from(overall) + (rng.next_usize(11) as i32) - 5).clamp(35, 95)
                    as u8,
                short_passing: (i32::from(overall) + (rng.next_usize(11) as i32) - 5).clamp(38, 95)
                    as u8,
                dribbling: (i32::from(overall) + (rng.next_usize(11) as i32) - 5).clamp(35, 95)
                    as u8,
                ball_control: (i32::from(overall) + (rng.next_usize(11) as i32) - 5).clamp(38, 95)
                    as u8,
                stamina,
            });
        }
    }
}

fn generate_league_matches(
    spec: LeagueSpec,
    league_teams: &[TeamRow],
    rng: &mut SplitMix64,
    matches: &mut Vec<MatchRow>,
) {
    let team_ids: Vec<u32> = league_teams.iter().map(|t| t.team_api_id).collect();
    let first_half = round_robin_pairs(&team_ids);
    let mut full_schedule = Vec::with_capacity(first_half.len() * 2);
    for rnd in &first_half {
        full_schedule.push(rnd.clone());
    }
    for rnd in &first_half {
        full_schedule.push(rnd.iter().map(|&(h, a)| (a, h)).collect());
    }

    for season_idx in 0..8u8 {
        // Season-specific small strength drift for realistic rank changes across 8 seasons.
        let season_drift: Vec<f64> = league_teams
            .iter()
            .map(|t| f64::from(t.strength) + (rng.next_f64() - 0.5) * 0.28)
            .collect();
        for (round_idx, pairs) in full_schedule.iter().enumerate() {
            let day_index = u16::from(season_idx) * 365 + (round_idx as u16) * 7;
            for &(home_id, away_id) in pairs {
                let h_pos = (home_id - u32::from(spec.id) * 1000 - 1) as usize;
                let a_pos = (away_id - u32::from(spec.id) * 1000 - 1) as usize;
                let h_str = season_drift[h_pos];
                let a_str = season_drift[a_pos];
                let lam_h = (1.50 + spec.scoring_bias + 0.65 * (h_str - a_str)).clamp(0.45, 3.4);
                let lam_a = (1.14 + spec.scoring_bias + 0.55 * (a_str - h_str)).clamp(0.35, 3.0);
                let id = (matches.len() as u32) + 1;
                matches.push(MatchRow {
                    id,
                    country_id: spec.id,
                    league_id: spec.id,
                    season_idx,
                    stage: (round_idx as u8) + 1,
                    day_index,
                    match_api_id: 500_000 + id,
                    home_team_api_id: home_id,
                    away_team_api_id: away_id,
                    home_team_goal: rng.next_poisson(lam_h),
                    away_team_goal: rng.next_poisson(lam_a),
                });
            }
        }
    }
}

impl SoccerDb {
    /// Generate the complete 7-table CC0 European-Soccer database deterministically from `seed`.
    #[must_use]
    pub fn generate(seed: u64) -> Self {
        let mut rng = SplitMix64::new(seed);
        let mut countries = Vec::with_capacity(LEAGUE_SPECS.len());
        let mut leagues = Vec::with_capacity(LEAGUE_SPECS.len());
        let mut teams = Vec::with_capacity(186);
        let mut team_attributes = Vec::with_capacity(744);
        let mut players = Vec::with_capacity(2604);
        let mut player_attributes = Vec::with_capacity(7812);
        let mut matches = Vec::with_capacity(24_592);
        let mut next_team_id = 0u32;

        for spec in LEAGUE_SPECS {
            countries.push(CountryRow {
                id: spec.id,
                name: spec.country,
                code: spec.code,
                lat_deg: spec.lat_deg,
                lon_deg: spec.lon_deg,
            });
            leagues.push(LeagueRow {
                id: spec.id,
                country_id: spec.id,
                name: spec.league_name,
                code: spec.code,
                team_count: spec.team_count,
            });
            let league_teams = generate_league_teams(spec, &mut next_team_id, &mut rng);
            for team in &league_teams {
                for snap in 0..4u8 {
                    let ta_id = (team_attributes.len() as u32) + 1;
                    let build_speed =
                        (42 + (team.strength * 28.0) as u8 + (rng.next_usize(12) as u8))
                            .clamp(30, 88);
                    team_attributes.push(TeamAttributesRow {
                        id: ta_id,
                        team_api_id: team.team_api_id,
                        season_idx: snap * 2,
                        build_up_play_speed: build_speed,
                    });
                }
                populate_squad_and_attrs(team, &mut rng, &mut players, &mut player_attributes);
            }
            generate_league_matches(spec, &league_teams, &mut rng, &mut matches);
            teams.extend(league_teams);
        }

        Self {
            seed,
            countries,
            leagues,
            teams,
            team_attributes,
            players,
            player_attributes,
            matches,
        }
    }

    /// Look up a league ID by short code (case-insensitive) or numeric ID string.
    /// Returns `None` for empty or unrecognized inputs instead of silently defaulting.
    #[must_use]
    pub fn try_resolve_league_id(&self, token: &str) -> Option<u16> {
        let up = token.trim().to_ascii_uppercase();
        if up.is_empty() {
            return None;
        }
        let mut id_buf = String::with_capacity(4);
        for l in &self.leagues {
            id_buf.clear();
            push_u32_ascii(&mut id_buf, u32::from(l.id));
            if l.code == up || id_buf == up {
                return Some(l.id);
            }
        }
        None
    }

    /// Look up a league ID by short code (case-insensitive) or numeric ID string, defaulting to 1 (ENG).
    #[must_use]
    pub fn resolve_league_id(&self, token: &str) -> u16 {
        self.try_resolve_league_id(token).unwrap_or(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_exact_7_table_counts_deterministically() {
        let a = SoccerDb::generate(DEFAULT_SEED);
        let b = SoccerDb::generate(DEFAULT_SEED);
        assert_eq!(a.countries.len(), 11);
        assert_eq!(a.leagues.len(), 11);
        assert_eq!(a.teams.len(), 186);
        // Verify global uniqueness of both team_long_name and team_short_name across all 11 leagues.
        let mut long_names = std::collections::BTreeSet::new();
        let mut short_names = std::collections::BTreeSet::new();
        for t in &a.teams {
            assert!(
                long_names.insert(t.team_long_name.as_str()),
                "duplicate team_long_name: {}",
                t.team_long_name
            );
            assert_eq!(
                t.team_short_name.len(),
                5,
                "expected 5-char CCC## short code: {}",
                t.team_short_name
            );
            assert!(
                short_names.insert(t.team_short_name.as_str()),
                "duplicate team_short_name: {}",
                t.team_short_name
            );
        }
        assert_eq!(a.team_attributes.len(), 186 * 4);
        assert_eq!(a.players.len(), 186 * 14);
        assert_eq!(a.player_attributes.len(), 186 * 14 * 3);
        assert_eq!(a.matches.len(), 24_592);
        assert_eq!(a.matches[0], b.matches[0]);
        assert_eq!(a.matches[24_591], b.matches[24_591]);

        // Verify home-advantage property and nullable stamina rows exist.
        let home_wins = a
            .matches
            .iter()
            .filter(|m| m.home_team_goal > m.away_team_goal)
            .count();
        let home_rate = (home_wins as f64) / (a.matches.len() as f64);
        assert!(
            (0.40..0.55).contains(&home_rate),
            "unexpected home win rate: {home_rate}"
        );
        assert!(a.player_attributes.iter().any(|p| p.stamina.is_none()));
        assert!(a.player_attributes.iter().any(|p| p.stamina.is_some()));

        assert_eq!(a.try_resolve_league_id("ENG"), Some(1));
        assert_eq!(a.try_resolve_league_id("ger"), Some(5));
        assert_eq!(a.try_resolve_league_id("11"), Some(11));
        assert_eq!(a.try_resolve_league_id("UNKNOWN"), None);
        assert_eq!(a.try_resolve_league_id(""), None);
        assert_eq!(a.resolve_league_id("ENG"), 1);
        assert_eq!(a.resolve_league_id("ger"), 5);
        assert_eq!(a.resolve_league_id("11"), 11);
        assert_eq!(a.resolve_league_id("UNKNOWN"), 1);
        let mut zero_buf = String::new();
        push_u32_ascii(&mut zero_buf, 0);
        assert_eq!(zero_buf, "0");
    }
}
