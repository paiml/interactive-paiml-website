//! `dds-sim-core` — Deterministic 100% synthetic CC0 European-Soccer 7-table generator
//! and analytical query engine for Databricks Data Science (C1–C6) WebGL2 simulations.

pub mod queries;
pub mod rng;
pub mod schema;

pub use queries::{
    FanoutStats, FilterCloudStats, JoinOutcome, LeagueMatchCount, ParquetColumnFootprint,
    PlayerSplitStats, SchemaEdge, SchemaNode, SchemaSummary, SeasonGoalRow, TeamGoalTotal,
    TeamPoints, TeamSeasonMatrix,
};
pub use rng::SplitMix64;
pub use schema::{
    CountryRow, LeagueRow, LeagueSpec, MatchRow, PlayerAttributesRow, PlayerRow, SoccerDb,
    TeamAttributesRow, TeamRow, DEFAULT_SEED, LEAGUE_SPECS, SEASONS,
};
