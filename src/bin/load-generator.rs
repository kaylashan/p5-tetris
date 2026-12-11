// In-process load generator: every bot is a thread, not a separate process.
use clap::Parser;
use p5_tetris::bot::{GoodBot, MultiPlayerBot, WeakBot};
use p5_tetris::client::Client;
use std::io;
use std::path::Path;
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
}

#[derive(Default)]
struct Stats {
    completed: AtomicUsize,
    errors: AtomicUsize,
    active: AtomicUsize,
}

fn play_game(server: &str, username: &str, resources: &str, weak: bool) -> io::Result<()> {
    let mut client = Client::connect(server)?.with_username(username);
    let game = client.matchmake()?;
    let res = Path::new(resources);
    if weak {
        game.play(|player, seed| WeakBot::new_for_game(res, player, seed))?;
    } else {
        game.play(|player, seed| GoodBot::new_for_game(res, player, seed))?;
    }
    Ok(())
}

// Small independent pseudorandom number generator
fn random_unit(state: &mut u64) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    ((*state >> 11) as f64 + 0.5) / 9007199254740992.0
}

fn exponential_delay(state: &mut u64, mean: f64) -> f64 {
    -mean * random_unit(state).ln()
}

// Scrambles the per-bot seeds so neighbouring bots do not get correlated delays.
fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)).max(1)
}

fn main() -> io::Result<()> {
    let args = Args::parse();
    if args.clients < 2 || args.duration == 0 || !args.mean_rest.is_finite() || args.mean_rest < 0.0 {
        return Err(io::Error::other("Invalid workload parameters"));
    }
    // Each in-progress game blocks one thread, so the pool must hold every client
    // (tokio's default limit is 512).
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .max_blocking_threads(args.clients + 16)
        .thread_stack_size(1 << 20)
        .build()?;
    rt.block_on(run(args))?;
    // Games still in progress at the deadline are abandoned, like the old kill().
    std::process::exit(0);
}

async fn run(args: Args) -> io::Result<()> {
    let args = Arc::new(args);
    let stats = Arc::new(Stats::default());
    let run_id = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();

    println!("Server: {}", args.server);
    println!("Clients: {}", args.clients);
    println!("Duration: {} seconds", args.duration);
    println!("Mean rest: {} seconds", args.mean_rest);

    // Register all bots before starting the workload.
    let mut usernames = Vec::new();
    for i in 0..args.clients {
        let username = format!("b{}_{}_{}", run_id, std::process::id(), i);
        Client::register(&args.server, &username)?;
        usernames.push(username);
    }
    println!("Registered {} bots", usernames.len());

    let start = Instant::now();
    let deadline = start + Duration::from_secs(args.duration);

    for (i, username) in usernames.into_iter().enumerate() {
        let args = Arc::clone(&args);
        let stats = Arc::clone(&stats);

        tokio::spawn(async move {
            let mut rng = splitmix(run_id ^ (i as u64 + 1));
            let weak = i % 2 == 0; // half strong, half weak

            // Stagger initial arrivals
            tokio::time::sleep(Duration::from_secs_f64(random_unit(&mut rng) * 2.0)).await;

            while Instant::now() < deadline {
                stats.active.fetch_add(1, Ordering::Relaxed);

                let (server, name, res) = (args.server.clone(), username.clone(), args.resources.clone());
                let result = tokio::task::spawn_blocking(move || play_game(&server, &name, &res, weak)).await;
                match result {
                    Ok(Ok(())) => stats.completed.fetch_add(1, Ordering::Relaxed),
                    _ => stats.errors.fetch_add(1, Ordering::Relaxed),
                };

                stats.active.fetch_sub(1, Ordering::Relaxed);

                let delay = exponential_delay(&mut rng, args.mean_rest).max(0.1);
                let remaining = deadline.saturating_duration_since(Instant::now());
                tokio::time::sleep(Duration::from_secs_f64(delay).min(remaining)).await;
            }
        });
    }

    // Print workload statistics every five seconds
    let mut active_sum = 0.0;
    let mut samples = 0;
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        tokio::time::sleep(Duration::from_secs(5).min(remaining)).await;

        let active = stats.active.load(Ordering::Relaxed);
        let completed = stats.completed.load(Ordering::Relaxed);
        let errors = stats.errors.load(Ordering::Relaxed);
        let percent = 100.0 * active as f64 / args.clients as f64;
        active_sum += percent;
        samples += 1;

        println!(
            "Elapsed={}s Active={}/{} ({:.1}%) Completed={} Errors={}",
            start.elapsed().as_secs(), active, args.clients, percent, completed, errors,
        );
    }

    println!("\n--- FINAL RESULTS ---");
    println!("Clients: {}", args.clients);
    println!("Duration: {} seconds", args.duration);
    println!("Completed player sessions: {}", stats.completed.load(Ordering::Relaxed));
    println!("Errors: {}", stats.errors.load(Ordering::Relaxed));
    if samples > 0 {
        println!("Average active population: {:.2}%", active_sum / samples as f64);
    }
    Ok(())
}