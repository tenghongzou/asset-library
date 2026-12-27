pub mod api;
pub mod assets;
pub mod config;
pub mod db;
pub mod kinds;
pub mod media;
pub mod scan;
pub mod server;
pub mod storage;
pub mod sys;
pub mod text;
pub mod watch;
pub mod worker;

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
