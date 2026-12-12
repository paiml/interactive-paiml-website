//! Deterministic analytical queries over `SoccerDb` backing the 11 Course 1 WebGL2 simulations
//! (and reusable by Courses 2–6).

use crate::schema::{SoccerDb, SEASONS};

/// League match count + country coordinates (`c1-globe-leagues`).
#[derive(Clone, Debug, PartialEq)]
pub struct LeagueMatchCount {
    pub league_id: u16,
    pub code: &'static str,
    pub country: &'static str,
    pub lat_deg: f32,
    pub lon_deg: f32,
    pub match_count: u32,
    pub total_goals: u32,
}

/// Per-season goal aggregate comparing two distinct pure-Rust execution plans
/// (single-pass bucket scan vs sort-and-run-group) over `SoccerDb` (`c1-two-engines`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeasonGoalRow {
    pub season_idx: u8,
    pub season_label: &'static str,
    pub match_count: u32,
    pub home_goals: u32,
    pub away_goals: u32,
    pub total_goals: u32,
}

/// Schema entity node (`c1-schema-graph`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchemaNode {
    pub name: &'static str,
    pub row_count: u32,
    pub is_hub: bool,
}

/// Foreign-key edge between two schema table indices (`c1-schema-graph`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchemaEdge {
    pub from_idx: usize,
    pub to_idx: usize,
    pub fk_column: &'static str,
}

/// Measured 7-table schema summary (`c1-schema-graph`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaSummary {
    pub nodes: [SchemaNode; 7],
    pub edges: [SchemaEdge; 7],
}

/// Estimated column byte size for Parquet columnar storage (`c1-parquet-columns`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParquetColumnFootprint {
    pub name: &'static str,
    pub bytes: u32,
    pub queried_default: bool,
}

/// Filter summary for `WHERE season = ...` (`c1-where-filter-cloud`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterCloudStats {
    pub total_rows: u32,
    pub survivor_rows: u32,
    pub dropped_rows: u32,
    pub season_idx: u8,
}

/// Normalization split summary for `Player` vs `Player_Attributes` (`c1-normalize-explode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerSplitStats {
    pub player_rows: u32,
    pub attr_rows: u32,
    pub snapshots_per_player: u32,
    pub shared_keys: u32,
}

/// Inner join match/drop summary (`c1-join-particles`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoinOutcome {
    pub left_rows: u32,
    pub right_rows: u32,
    pub matched_rows: u32,
    pub unmatched_left: u32,
}

/// Join fan-out check summary (`c1-fanout-check`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FanoutStats {
    pub base_rows: u32,
    pub total_keys: u32,
    pub dup_keys: u32,
    pub dup_factor: u32,
    pub output_rows: u32,
}

/// Per-team goal totals for grouping & bar elevation (`c1-group-bars`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamGoalTotal {
    pub team_api_id: u32,
    pub short_name: String,
    pub home_goals: u32,
    pub away_goals: u32,
    pub total_goals: u32,
}

/// Team × season goal heightfield (`c1-season-team-terrain`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamSeasonMatrix {
    pub league_id: u16,
    pub team_names: Vec<String>,
    /// Row-major `team_idx * 8 + season_idx`.
    pub goals: Vec<u16>,
    pub max_goals: u16,
}

/// Team points in a single season (`c1-points-race`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamPoints {
    pub team_api_id: u32,
    pub short_name: String,
    pub points: u16,
    pub wins: u8,
    pub draws: u8,
    pub goals_for: u16,
}

impl SoccerDb {
    /// C1 1.1.5: Exact deterministic match counts per league & country.
    #[must_use]
    pub fn league_match_counts(&self) -> Vec<LeagueMatchCount> {
        let mut counts = [0u32; 11];
        let mut goals = [0u32; 11];
        for m in &self.matches {
            let idx = usize::from(m.league_id - 1);
            counts[idx] += 1;
            goals[idx] += u32::from(m.home_team_goal) + u32::from(m.away_team_goal);
        }
        self.countries
            .iter()
            .enumerate()
            .map(|(i, c)| LeagueMatchCount {
                league_id: c.id,
                code: c.code,
                country: c.name,
                lat_deg: c.lat_deg,
                lon_deg: c.lon_deg,
                match_count: counts[i],
                total_goals: goals[i],
            })
            .collect()
    }

    /// C1 1.2.3 (single-pass bucket scan): Direct-indexed `GROUP BY season` bucket aggregation
    /// over `SoccerDb` (pure Rust, no external SQL engine).
    #[must_use]
    pub fn goals_per_season_sql(&self, league_id: u16) -> [SeasonGoalRow; 8] {
        let mut mc = [0u32; 8];
        let mut hg = [0u32; 8];
        let mut ag = [0u32; 8];
        for m in &self.matches {
            if m.league_id == league_id {
                let s = usize::from(m.season_idx);
                mc[s] += 1;
                hg[s] += u32::from(m.home_team_goal);
                ag[s] += u32::from(m.away_team_goal);
            }
        }
        std::array::from_fn(|s| SeasonGoalRow {
            season_idx: s as u8,
            season_label: SEASONS[s],
            match_count: mc[s],
            home_goals: hg[s],
            away_goals: ag[s],
            total_goals: hg[s] + ag[s],
        })
    }

    /// C1 1.2.3 (sort-and-run-group path): Materializes `(season_idx, home, away)` tuples for
    /// `league_id`, orders them by `season_idx` via an 8-key counting sort, and reduces contiguous
    /// runs via `chunk_by` — a genuinely distinct sort-group plan vs `goals_per_season_sql`'s
    /// single-pass bucket scan.
    #[must_use]
    pub fn goals_per_season_python(&self, league_id: u16) -> [SeasonGoalRow; 8] {
        let sorted = sort_league_goal_rows(&self.matches, league_id);
        let mut out: [SeasonGoalRow; 8] = std::array::from_fn(|s| SeasonGoalRow {
            season_idx: s as u8,
            season_label: SEASONS[s],
            match_count: 0,
            home_goals: 0,
            away_goals: 0,
            total_goals: 0,
        });
        for run in sorted.chunk_by(|a, b| a.0 == b.0) {
            let s = usize::from(run[0].0);
            let home: u32 = run.iter().map(|&(_, h, _)| u32::from(h)).sum();
            let away: u32 = run.iter().map(|&(_, _, a)| u32::from(a)).sum();
            out[s].match_count = run.len() as u32;
            out[s].home_goals = home;
            out[s].away_goals = away;
            out[s].total_goals = home + away;
        }
        out
    }

    /// C1 1.2.3: Cross-plan parity check verifying single-pass bucket scan equals
    /// sort-and-run-group aggregation over the same `SoccerDb`.
    #[must_use]
    pub fn two_engines_parity(&self, league_id: u16) -> bool {
        self.goals_per_season_sql(league_id) == self.goals_per_season_python(league_id)
    }

    /// C1 1.3.2: Measured 7-table schema graph (`Match` is index 0 hub).
    #[must_use]
    pub fn schema_summary(&self) -> SchemaSummary {
        let nodes = [
            SchemaNode {
                name: "Match",
                row_count: self.matches.len() as u32,
                is_hub: true,
            },
            SchemaNode {
                name: "Player_Attributes",
                row_count: self.player_attributes.len() as u32,
                is_hub: false,
            },
            SchemaNode {
                name: "Player",
                row_count: self.players.len() as u32,
                is_hub: false,
            },
            SchemaNode {
                name: "Team_Attributes",
                row_count: self.team_attributes.len() as u32,
                is_hub: false,
            },
            SchemaNode {
                name: "Team",
                row_count: self.teams.len() as u32,
                is_hub: false,
            },
            SchemaNode {
                name: "League",
                row_count: self.leagues.len() as u32,
                is_hub: false,
            },
            SchemaNode {
                name: "Country",
                row_count: self.countries.len() as u32,
                is_hub: false,
            },
        ];
        let edges = [
            SchemaEdge {
                from_idx: 0,
                to_idx: 6,
                fk_column: "country_id",
            },
            SchemaEdge {
                from_idx: 0,
                to_idx: 5,
                fk_column: "league_id",
            },
            SchemaEdge {
                from_idx: 0,
                to_idx: 4,
                fk_column: "home_team_api_id",
            },
            SchemaEdge {
                from_idx: 0,
                to_idx: 4,
                fk_column: "away_team_api_id",
            },
            SchemaEdge {
                from_idx: 5,
                to_idx: 6,
                fk_column: "country_id",
            },
            SchemaEdge {
                from_idx: 3,
                to_idx: 4,
                fk_column: "team_api_id",
            },
            SchemaEdge {
                from_idx: 1,
                to_idx: 2,
                fk_column: "player_api_id",
            },
        ];
        SchemaSummary { nodes, edges }
    }

    /// C1 1.3.3: Deterministic schema-derived Parquet column byte footprint estimates for
    /// 10 real `MatchRow` fields (plain + dictionary/RLE sizing model, not an external file).
    #[must_use]
    pub fn match_parquet_column_bytes(&self) -> [ParquetColumnFootprint; 10] {
        let n = self.matches.len() as u32;
        [
            ParquetColumnFootprint {
                name: "id",
                bytes: n * 4,
                queried_default: false,
            },
            ParquetColumnFootprint {
                name: "country_id",
                bytes: (n / 8) + 256,
                queried_default: false,
            },
            ParquetColumnFootprint {
                name: "league_id",
                bytes: (n / 8) + 256,
                queried_default: false,
            },
            ParquetColumnFootprint {
                name: "season_idx",
                bytes: (n / 6) + 512,
                queried_default: true,
            },
            ParquetColumnFootprint {
                name: "stage",
                bytes: (n / 4) + 256,
                queried_default: false,
            },
            ParquetColumnFootprint {
                name: "match_api_id",
                bytes: n * 4,
                queried_default: false,
            },
            ParquetColumnFootprint {
                name: "home_team_api_id",
                bytes: n * 2,
                queried_default: false,
            },
            ParquetColumnFootprint {
                name: "away_team_api_id",
                bytes: n * 2,
                queried_default: false,
            },
            ParquetColumnFootprint {
                name: "home_team_goal",
                bytes: (n / 2) + 128,
                queried_default: true,
            },
            ParquetColumnFootprint {
                name: "away_team_goal",
                bytes: (n / 2) + 128,
                queried_default: true,
            },
        ]
    }

    /// C1 2.1.3: Exact `WHERE season = SEASONS[season_idx]` survivor counts.
    #[must_use]
    pub fn filter_matches_by_season(&self, season_idx: u8) -> FilterCloudStats {
        let clamped = season_idx.min(7);
        let total = self.matches.len() as u32;
        let survivors = self
            .matches
            .iter()
            .filter(|m| m.season_idx == clamped)
            .count() as u32;
        FilterCloudStats {
            total_rows: total,
            survivor_rows: survivors,
            dropped_rows: total - survivors,
            season_idx: clamped,
        }
    }

    /// C1 2.2.2: Exact 1:N `Player` -> `Player_Attributes` split stats on `player_api_id`.
    #[must_use]
    pub fn player_attribute_split_stats(&self) -> PlayerSplitStats {
        let players = self.players.len() as u32;
        let attrs = self.player_attributes.len() as u32;
        PlayerSplitStats {
            player_rows: players,
            attr_rows: attrs,
            snapshots_per_player: attrs / players.max(1),
            shared_keys: players,
        }
    }

    /// C1 2.2.3: Inner join `Match.home_team_api_id = Team.team_api_id`, optionally dropping
    /// `dropped_teams` right-side teams to visualize unmatched particles falling out.
    #[must_use]
    pub fn inner_join_matches_teams(&self, league_id: u16, dropped_teams: usize) -> JoinOutcome {
        let league_teams: Vec<u32> = self
            .teams
            .iter()
            .filter(|t| t.league_id == league_id)
            .map(|t| t.team_api_id)
            .collect();
        if league_teams.is_empty() {
            return JoinOutcome {
                left_rows: 0,
                right_rows: 0,
                matched_rows: 0,
                unmatched_left: 0,
            };
        }
        let keep_count = league_teams.len().saturating_sub(dropped_teams).max(1);
        let kept = &league_teams[..keep_count];
        let mut left_rows = 0u32;
        let mut matched_rows = 0u32;
        for m in &self.matches {
            if m.league_id == league_id {
                left_rows += 1;
                if kept.contains(&m.home_team_api_id) {
                    matched_rows += 1;
                }
            }
        }
        JoinOutcome {
            left_rows,
            right_rows: keep_count as u32,
            matched_rows,
            unmatched_left: left_rows - matched_rows,
        }
    }

    /// C1 2.2.5: Fan-out multiplication when joining `Match` to a right-hand table where
    /// `dup_keys` team keys appear `dup_factor` times instead of once.
    #[must_use]
    pub fn fanout_simulation(
        &self,
        league_id: u16,
        dup_keys: usize,
        dup_factor: u32,
    ) -> FanoutStats {
        let league_teams: Vec<u32> = self
            .teams
            .iter()
            .filter(|t| t.league_id == league_id)
            .map(|t| t.team_api_id)
            .collect();
        let factor = dup_factor.clamp(1, 6);
        let dup_n = dup_keys.min(league_teams.len());
        let dup_slice = &league_teams[..dup_n];
        let mut base_rows = 0u32;
        let mut output_rows = 0u32;
        for m in &self.matches {
            if m.league_id == league_id {
                base_rows += 1;
                let mult = if dup_slice.contains(&m.home_team_api_id) {
                    factor
                } else {
                    1
                };
                output_rows += mult;
            }
        }
        FanoutStats {
            base_rows,
            total_keys: league_teams.len() as u32,
            dup_keys: dup_n as u32,
            dup_factor: factor,
            output_rows,
        }
    }

    /// C1 2.3.2: Per-team home + away goal totals for `league_id` in `season_idx`, sorted descending.
    #[must_use]
    pub fn team_goal_totals(&self, league_id: u16, season_idx: u8) -> Vec<TeamGoalTotal> {
        let clamped = season_idx.min(7);
        let mut totals: Vec<TeamGoalTotal> = self
            .teams
            .iter()
            .filter(|t| t.league_id == league_id)
            .map(|t| TeamGoalTotal {
                team_api_id: t.team_api_id,
                short_name: t.team_short_name.clone(),
                home_goals: 0,
                away_goals: 0,
                total_goals: 0,
            })
            .collect();
        for m in &self.matches {
            if m.league_id == league_id && m.season_idx == clamped {
                for t in &mut totals {
                    if t.team_api_id == m.home_team_api_id {
                        t.home_goals += u32::from(m.home_team_goal);
                    } else if t.team_api_id == m.away_team_api_id {
                        t.away_goals += u32::from(m.away_team_goal);
                    }
                }
            }
        }
        for t in &mut totals {
            t.total_goals = t.home_goals + t.away_goals;
        }
        totals.sort_by(|a, b| {
            b.total_goals
                .cmp(&a.total_goals)
                .then_with(|| a.short_name.cmp(&b.short_name))
        });
        totals
    }

    /// C1 2.3.4: Team × 8-season goal heightfield matrix for `league_id`.
    #[must_use]
    pub fn team_season_goal_matrix(&self, league_id: u16) -> TeamSeasonMatrix {
        let league_teams: Vec<&crate::schema::TeamRow> = self
            .teams
            .iter()
            .filter(|t| t.league_id == league_id)
            .collect();
        let n_teams = league_teams.len();
        let mut goals = vec![0u16; n_teams * 8];
        for m in &self.matches {
            if m.league_id == league_id {
                let s = usize::from(m.season_idx);
                for (ti, team) in league_teams.iter().enumerate() {
                    if team.team_api_id == m.home_team_api_id {
                        goals[ti * 8 + s] += u16::from(m.home_team_goal);
                    } else if team.team_api_id == m.away_team_api_id {
                        goals[ti * 8 + s] += u16::from(m.away_team_goal);
                    }
                }
            }
        }
        let max_goals = goals.iter().copied().max().unwrap_or(1).max(1);
        TeamSeasonMatrix {
            league_id,
            team_names: league_teams
                .iter()
                .map(|t| t.team_short_name.clone())
                .collect(),
            goals,
            max_goals,
        }
    }
}

fn sort_league_goal_rows(matches: &[crate::schema::MatchRow], league_id: u16) -> Vec<(u8, u8, u8)> {
    let mut counts = [0usize; 8];
    let mut total = 0usize;
    for m in matches {
        if m.league_id == league_id {
            counts[usize::from(m.season_idx)] += 1;
            total += 1;
        }
    }
    let mut offsets = [0usize; 8];
    let mut acc = 0usize;
    for s in 0..8 {
        offsets[s] = acc;
        acc += counts[s];
    }
    let mut sorted = vec![(0u8, 0u8, 0u8); total];
    for m in matches {
        if m.league_id == league_id {
            let s = usize::from(m.season_idx);
            sorted[offsets[s]] = (m.season_idx, m.home_team_goal, m.away_team_goal);
            offsets[s] += 1;
        }
    }
    sorted
}

fn match_points_tuple(home_goal: u8, away_goal: u8) -> (u16, u16, u8, u8, u8) {
    match home_goal.cmp(&away_goal) {
        std::cmp::Ordering::Greater => (3, 0, 1, 0, 0),
        std::cmp::Ordering::Less => (0, 3, 0, 1, 0),
        std::cmp::Ordering::Equal => (1, 1, 0, 0, 1),
    }
}

fn credit_match_points(table: &mut [TeamPoints], m: &crate::schema::MatchRow) {
    let (h_pts, a_pts, h_w, a_w, draw) = match_points_tuple(m.home_team_goal, m.away_team_goal);
    for row in table.iter_mut() {
        if row.team_api_id == m.home_team_api_id {
            row.points += h_pts;
            row.wins += h_w;
            row.draws += draw;
            row.goals_for += u16::from(m.home_team_goal);
        } else if row.team_api_id == m.away_team_api_id {
            row.points += a_pts;
            row.wins += a_w;
            row.draws += draw;
            row.goals_for += u16::from(m.away_team_goal);
        }
    }
}

impl SoccerDb {
    /// C1 3.1.4: Points per team per season (3 win, 1 draw, deterministic name tie-break).
    #[must_use]
    pub fn season_points_race(&self, league_id: u16) -> [Vec<TeamPoints>; 8] {
        let league_teams: Vec<&crate::schema::TeamRow> = self
            .teams
            .iter()
            .filter(|t| t.league_id == league_id)
            .collect();
        let mut tables: [Vec<TeamPoints>; 8] = std::array::from_fn(|_| {
            league_teams
                .iter()
                .map(|t| TeamPoints {
                    team_api_id: t.team_api_id,
                    short_name: t.team_short_name.clone(),
                    points: 0,
                    wins: 0,
                    draws: 0,
                    goals_for: 0,
                })
                .collect()
        });

        for m in self.matches.iter().filter(|m| m.league_id == league_id) {
            credit_match_points(&mut tables[usize::from(m.season_idx)], m);
        }

        for table in &mut tables {
            table.sort_by(|a, b| {
                b.points
                    .cmp(&a.points)
                    .then_with(|| a.short_name.cmp(&b.short_name))
            });
        }
        tables
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::DEFAULT_SEED;

    #[test]
    fn all_c1_queries_produce_exact_invariants() {
        let db = SoccerDb::generate(DEFAULT_SEED);

        // 1.1.5 Globe league counts
        let lmc = db.league_match_counts();
        assert_eq!(lmc.len(), 11);
        let total_m: u32 = lmc.iter().map(|r| r.match_count).sum();
        assert_eq!(total_m as usize, db.matches.len());
        assert_eq!(lmc[0].match_count, 3040);
        assert_eq!(lmc[10].match_count, 720);

        // 1.2.3 Two engines parity
        for lid in 1..=11u16 {
            assert!(db.two_engines_parity(lid));
        }
        let sql_epl = db.goals_per_season_sql(1);
        assert_eq!(sql_epl[0].match_count, 380);
        assert_eq!(
            sql_epl[0].total_goals,
            sql_epl[0].home_goals + sql_epl[0].away_goals
        );

        // 1.3.2 Schema summary
        let schema = db.schema_summary();
        assert!(schema.nodes[0].is_hub);
        assert_eq!(schema.nodes[0].name, "Match");
        assert_eq!(schema.nodes[0].row_count as usize, db.matches.len());
        assert_eq!(schema.edges.len(), 7);

        // 1.3.3 Parquet column footprints (real MatchRow fields only)
        let cols = db.match_parquet_column_bytes();
        assert_eq!(cols.len(), 10);
        assert!(cols.iter().any(|c| c.name == "away_team_goal"));
        assert!(cols.iter().any(|c| c.name == "stage"));
        let queried_bytes: u32 = cols
            .iter()
            .filter(|c| c.queried_default)
            .map(|c| c.bytes)
            .sum();
        let total_bytes: u32 = cols.iter().map(|c| c.bytes).sum();
        assert!(queried_bytes < total_bytes / 4);

        // 2.1.3 WHERE filter cloud
        let filt = db.filter_matches_by_season(7);
        assert_eq!(filt.survivor_rows + filt.dropped_rows, filt.total_rows);
        assert_eq!(filt.survivor_rows * 8, filt.total_rows);

        // 2.2.2 Normalize explode
        let split = db.player_attribute_split_stats();
        assert_eq!(split.snapshots_per_player, 3);
        assert_eq!(split.attr_rows, split.player_rows * 3);

        // 2.2.3 Inner join particles
        let j_full = db.inner_join_matches_teams(1, 0);
        assert_eq!(j_full.unmatched_left, 0);
        assert_eq!(j_full.matched_rows, j_full.left_rows);
        let j_drop = db.inner_join_matches_teams(1, 4);
        assert!(j_drop.unmatched_left > 0);
        assert_eq!(
            j_drop.matched_rows + j_drop.unmatched_left,
            j_drop.left_rows
        );
        let j_empty = db.inner_join_matches_teams(999, 4);
        assert_eq!(
            j_empty,
            JoinOutcome {
                left_rows: 0,
                right_rows: 0,
                matched_rows: 0,
                unmatched_left: 0,
            }
        );

        // 2.2.5 Fanout check
        let f1 = db.fanout_simulation(1, 4, 3);
        assert!(f1.output_rows > f1.base_rows);
        assert_eq!(f1.total_keys, 20);
        assert_eq!(f1.dup_keys, 4);
        assert_eq!(f1.dup_factor, 3);

        // 2.3.2 Group bars
        let totals = db.team_goal_totals(1, 0);
        assert_eq!(totals.len(), 20);
        assert!(totals[0].total_goals >= totals[19].total_goals);

        // 2.3.4 Season x Team terrain
        let mat = db.team_season_goal_matrix(1);
        assert_eq!(mat.team_names.len(), 20);
        assert_eq!(mat.goals.len(), 160);
        assert!(mat.max_goals > 20);

        // 3.1.4 Points race
        let race = db.season_points_race(1);
        assert_eq!(race[0].len(), 20);
        assert!(race[0][0].points >= race[0][19].points);
        assert!(race[0][0].points <= 38 * 3);
    }
}

#[cfg(test)]
mod match_points_tuple_pins {
    use super::*;

    #[test]
    fn home_win_awards_three_points_to_home() {
        assert_eq!(match_points_tuple(4, 2), (3, 0, 1, 0, 0));
    }

    #[test]
    fn away_win_awards_three_points_to_away() {
        assert_eq!(match_points_tuple(1, 3), (0, 3, 0, 1, 0));
    }

    #[test]
    fn draw_splits_one_point_each() {
        assert_eq!(match_points_tuple(5, 5), (1, 1, 0, 0, 1));
    }
}

#[cfg(test)]
mod fanout_and_season_clamp_pins {
    use super::*;
    use crate::schema::DEFAULT_SEED;

    #[test]
    fn dup_factor_zero_clamps_to_one() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let zero = db.fanout_simulation(1, 4, 0);
        let one = db.fanout_simulation(1, 4, 1);
        assert_eq!(zero.dup_factor, 1);
        assert_eq!(zero.output_rows, one.output_rows);
        assert_eq!(one.output_rows, one.base_rows);
    }

    #[test]
    fn dup_factor_upper_clamp_pins_six_with_straddle() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let five = db.fanout_simulation(1, 4, 5);
        let six = db.fanout_simulation(1, 4, 6);
        let seven = db.fanout_simulation(1, 4, 7);
        assert_eq!(five.dup_factor, 5);
        assert_eq!(six.dup_factor, 6);
        assert_eq!(seven.dup_factor, 6);
        assert_eq!(seven.output_rows, six.output_rows);
        assert!(six.output_rows > five.output_rows);
    }

    #[test]
    fn season_index_upper_clamp_pins_seven_with_straddle() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        assert_eq!(db.filter_matches_by_season(6).season_idx, 6);
        assert_eq!(db.filter_matches_by_season(7).season_idx, 7);
        assert_eq!(db.filter_matches_by_season(8).season_idx, 7);
        assert_eq!(
            db.filter_matches_by_season(9),
            db.filter_matches_by_season(7)
        );
    }

    #[test]
    fn team_goal_totals_season_nine_equals_season_seven() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        assert_eq!(db.team_goal_totals(1, 9), db.team_goal_totals(1, 7));
        assert_eq!(db.team_goal_totals(1, 7).len(), 20);
    }
}

#[cfg(test)]
mod fanout_dup_keys_league_edge {
    use super::*;
    use crate::schema::DEFAULT_SEED;

    #[test]
    fn dup_keys_at_league_size_keeps_all_twenty_teams() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let at_size = db.fanout_simulation(1, 20, 3);
        assert_eq!(at_size.total_keys, 20);
        assert_eq!(at_size.dup_keys, 20);
        assert_eq!(db.inner_join_matches_teams(1, 0).unmatched_left, 0);
        assert_eq!(at_size.output_rows, at_size.base_rows * 3);
    }

    #[test]
    fn dup_keys_one_over_league_size_clamps_to_twenty() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let at_size = db.fanout_simulation(1, 20, 3);
        let over = db.fanout_simulation(1, 21, 3);
        assert_eq!(over.dup_keys, 20);
        assert_eq!(over.total_keys, at_size.total_keys);
        assert_eq!(over.base_rows, at_size.base_rows);
        assert_eq!(over.output_rows, at_size.output_rows);
    }

    #[test]
    fn dup_keys_one_under_league_size_keeps_nineteen_teams() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let under = db.fanout_simulation(1, 19, 3);
        let dropped = db.inner_join_matches_teams(1, 1);
        assert_eq!(under.dup_keys, 19);
        assert_eq!(under.total_keys, 20);
        assert_eq!(
            under.output_rows,
            under.base_rows + 2 * dropped.matched_rows
        );
    }
}

#[cfg(test)]
mod join_keep_floor_bounds {
    use super::*;
    use crate::schema::DEFAULT_SEED;

    #[test]
    fn join_keeps_one_team_under_at_and_over_league_size() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let n = db.inner_join_matches_teams(1, 0).right_rows as usize;
        assert_eq!(db.inner_join_matches_teams(1, n - 1).right_rows, 1);
        let at = db.inner_join_matches_teams(1, n);
        assert_eq!(at.right_rows, 1);
        let over = db.inner_join_matches_teams(1, n + 1);
        assert_eq!(over.right_rows, 1);
        assert_eq!(over, at);
    }
}
