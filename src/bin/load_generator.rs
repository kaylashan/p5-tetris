
use clap::Parser;
use p5_tetris::bot::{GoodBot, BadBot, MultiPlayerBot};
use p5_tetris::client::Client;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Parser)]
struct Args {
    #[arg(long)]
    server: String,
    #[arg(long, default_value_t = 10)]
    clients: usize,
    #[arg(long, default_value_t = 1800)]
    duration: u64,
    #[arg(long, default_value = "resources")]
    resources: String,
    #[arg(long, default_value_t = 15.0)]
    mean_rest: f64,
    #[arg(long, default_value_t = false)]
    worker: bool,
    #[arg(long, default_value = "")]
    username: String,
    #[arg(long, default_value_t = false)]
    weak: bool,
}

#[derive(Default)]
struct Stats {
    completed: AtomicUsize,
    errors: AtomicUsize,
    active: AtomicUsize,
}

fn play_game(args: &Args) -> std::io::Result<()> {
    let mut client = Client::connect(&args.server)?
        .with_username(&args.username);

    let game = client.matchmake()?;

    if args.weak {
        game.play(|player, seed| {
            BadBot::new_for_game(
                Path::new(&args.resources),
                player,
                seed,
            )
        })?;
    } else {
        game.play(|player, seed| {
            GoodBot::new_for_game(
                Path::new(&args.resources),
                player,
                seed,
            )
        })?;
    }

    Ok(())
}

// Small independent pseudorandom number generatro
fn random_unit(state: &mut u64) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    ((*state >> 11) as f64 + 0.5)
        / 9007199254740992.0
}

fn exponential_delay(state: &mut u64, mean: f64) -> f64 {
    -mean * random_unit(state).ln()
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let args = Args::parse();

    // Worker mode plays exactly one game
    if args.worker {
        return play_game(&args);
    }

    if args.clients < 2
        || args.duration == 0
        || !args.mean_rest.is_finite()
        || args.mean_rest < 0.0
    {
        return Err(std::io::Error::other(
            "Invalid workload parameters"
        ));
    }

    let args = Arc::new(args);
    let stats = Arc::new(Stats::default());

    let executable = std::env::current_exe()?;

    let run_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();

    println!("Server: {}", args.server);
    println!("Clients: {}", args.clients);
    println!("Duration: {} seconds", args.duration);
    println!("Mean rest: {} seconds", args.mean_rest);

    // Register all bots before starting the workload.
    let mut usernames = Vec::new();

    for i in 0..args.clients {
        let username = format!(
            "b{}_{}_{}",
            run_id,
            std::process::id(),
            i
        );

        Client::register(&args.server, &username)?;
        usernames.push(username);
    }

    println!("Registered {} bots", usernames.len());

    let start = Instant::now();
    let deadline = start + Duration::from_secs(args.duration);
    let mut tasks = Vec::new();

    for (i, username) in usernames.into_iter().enumerate() {
        let args = Arc::clone(&args);
        let stats = Arc::clone(&stats);
        let executable = executable.clone();

        tasks.push(tokio::spawn(async move {
            let mut rng = (run_id ^ (i as u64 + 1))
                .wrapping_add(1)
                .max(1);

            // Stagger initial arrivals
            tokio::time::sleep(
                Duration::from_secs_f64(
                    random_unit(&mut rng) * 2.0
                )
            ).await;

            while Instant::now() < deadline {
                let mut cmd = Command::new(&executable);

                cmd.arg("--worker")
                    .arg("--server")
                    .arg(&args.server)
                    .arg("--username")
                    .arg(&username)
                    .arg("--resources")
                    .arg(&args.resources);

                // Half strong bots, half weak bots.
                if i % 2 == 0 {
                    cmd.arg("--weak");
                }

                cmd.stdout(std::process::Stdio::null());
                cmd.stderr(std::process::Stdio::null());

                stats.active.fetch_add(1, Ordering::Relaxed);

                match cmd.spawn() {
                    Ok(mut child) => {
                        loop {
                            match child.try_wait() {
                                Ok(Some(status)) => {
                                    if status.success() {
                                        stats.completed.fetch_add(
                                            1, Ordering::Relaxed
                                        );
                                    } else {
                                        stats.errors.fetch_add(
                                            1, Ordering::Relaxed
                                        );
                                    }
                                    break;
                                }

                                Ok(None) => {
                                    if Instant::now() >= deadline {
                                        let _ = child.kill();
                                        let _ = child.wait();
                                        break;
                                    }

                                    tokio::time::sleep(
                                        Duration::from_millis(100)
                                    ).await;
                                }

                                Err(_) => {
                                    stats.errors.fetch_add(
                                        1, Ordering::Relaxed
                                    );
                                    let _ = child.kill();
                                    let _ = child.wait();
                                    break;
                                }
                            }
                        }
                    }

                    Err(_) => {
                        stats.errors.fetch_add(
                            1, Ordering::Relaxed
                        );
                    }
                }

                stats.active.fetch_sub(1, Ordering::Relaxed);

                let delay = exponential_delay(
                    &mut rng,
                    args.mean_rest,
                ).max(0.1);

                let remaining = deadline
                    .saturating_duration_since(Instant::now());

                tokio::time::sleep(
                    Duration::from_secs_f64(delay).min(remaining)
                ).await;
            }
        }));
    }

    // Print workload statistics every five seconds
    let mut active_sum = 0.0;
    let mut samples = 0;
    while Instant::now() < deadline {
        let remaining = deadline
            .saturating_duration_since(Instant::now());

        tokio::time::sleep(
            Duration::from_secs(5).min(remaining)
        ).await;

        let active = stats.active.load(Ordering::Relaxed);
        let completed = stats.completed.load(Ordering::Relaxed);
        let errors = stats.errors.load(Ordering::Relaxed);

        let percent = 100.0 * active as f64
            / args.clients as f64;

        active_sum += percent;
        samples += 1;

        println!(
            "Elapsed={}s Active={}/{} ({:.1}%) Completed={} Errors={}",
            start.elapsed().as_secs(),
            active,
            args.clients,
            percent,
            completed,
            errors,
        );
    }

    for task in tasks {
        let _ = task.await;
    }

    println!("\n--- FINAL RESULTS ---");
    println!("Clients: {}", args.clients);
    println!("Duration: {} seconds", args.duration);

    println!(
        "Completed player sessions: {}",
        stats.completed.load(Ordering::Relaxed)
    );

    println!(
        "Errors: {}",
        stats.errors.load(Ordering::Relaxed)
    );

    if samples > 0 {
        println!(
            "Average active population: {:.2}%",
            active_sum / samples as f64
        );
    }

    Ok(())
}
