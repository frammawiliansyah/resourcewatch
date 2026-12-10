mod api;
mod config;
mod db;
mod error;
mod metrics;
mod retention;
mod state;

use config::Config;
use state::AppState;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};

/// Sampling interval while no dashboard is connected.
const IDLE_INTERVAL: Duration = Duration::from_secs(5);

#[tokio::main(flavor = "current_thread")]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let config = Config::load();
    tracing::info!(
        "starting resourcewatch on {}:{}",
        config.server.bind_addr,
        config.server.port
    );

    let mut collector = metrics::Collector::new();
    let first_snapshot = collector.tick();

    let (latest_tx, latest_rx) = watch::channel(first_snapshot);
    let (history_tx, history_rx) = mpsc::channel(32);

    retention::spawn_writer(
        config.database.path.clone(),
        config.retention.retention_days,
        config.retention.cleanup_interval_secs,
        history_rx,
    );

    let live_interval = Duration::from_millis(config.polling.poll_interval_ms.max(100));
    let history_interval = Duration::from_secs(config.polling.history_interval_secs);
    let viewers = Arc::new(AtomicUsize::new(0));

    let collector_viewers = viewers.clone();
    let collector_thread = std::thread::Builder::new()
        .name("collector".into())
        .spawn(move || {
            let mut last_history = Instant::now();
            loop {
                // A new viewer unparks the thread, so it never waits out an idle interval.
                std::thread::park_timeout(if collector_viewers.load(Ordering::Relaxed) > 0 {
                    live_interval
                } else {
                    IDLE_INTERVAL.max(live_interval)
                });
                let snapshot = collector.tick();

                // Half a live tick of slack so timer jitter doesn't skip a slot.
                if last_history.elapsed() + live_interval / 2 >= history_interval {
                    last_history = Instant::now();
                    let _ = history_tx.try_send(snapshot.clone());
                }

                if latest_tx.send(snapshot).is_err() {
                    break;
                }
            }
        })
        .expect("failed to start collector thread")
        .thread()
        .clone();

    let state = AppState {
        config: std::sync::Arc::new(config.clone()),
        latest: latest_rx,
        start_time: Instant::now(),
        viewers,
        collector: collector_thread,
    };

    let app = api::build_router(state);

    let addr = format!("{}:{}", config.server.bind_addr, config.server.port);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| panic!("failed to bind {addr}: {e}"));
    tracing::info!("listening on {addr}");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .expect("server error");
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}
