//! Trains the network that judges positions, from the samples written by
//! examples/selfplay.rs. No machine learning library is used.
//!
//! Usage: cargo run --release --example train -- <samples>... <output> <passes> <rate> <seed>
//!
//! There may be several folders of samples, one per generation. All of them
//! teach, but only the first one measures.
//!
//! The output folder gets network.f32, with the weights as 32-bit floats,
//! network.bin, with whole numbers, which the engine reads (src/network.rs),
//! training.jsonl, with one line per pass for tools/watch.py, and result.json,
//! with the comparison between the network and the current evaluation.
//!
//! The network sees a position twice, once from each side. Each view adds up
//! one row of weights per piece on the board into `HIDDEN` numbers, limits them
//! to 0..1 and squares them. The output is a weighted sum of both views, with
//! the side to move first. The sigmoid of the output is the expected result,
//! from 0 (loss) to 1 (win).
//!
//! One in every 20 games never takes part in the training. Those of the first
//! folder measure it; those of the other folders are left out.
//! The same command always gives the same network, whatever the number of
//! threads.

use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

use lbf_chess::eval::Evaluator;
use lbf_chess::network::{
    HIDDEN, INPUTS, Judge, MAX_INPUT_WEIGHT, MAX_OUTPUT_WEIGHT, Network, WEIGHTS,
};
use lbf_chess::position::Position;
use lbf_chess::sample::{SAMPLE_BYTES, Sample};
use lbf_chess::types::Color;

/// Where each part of the network starts. The rows of the inputs come first.
const BIASES: usize = INPUTS * HIDDEN;
const OUTPUTS: usize = BIASES + HIDDEN;
const OUTPUT_BIAS: usize = OUTPUTS + 2 * HIDDEN;

/// How much of the target is the score of the search; the rest is the result.
const SCORE_SHARE: f32 = 0.7;
const HELD_OUT: u32 = 20;
const BATCH: usize = 16_384;
/// Batches are always split in this many parts, added up in order, so that the
/// result does not depend on the number of threads.
const PARTS: usize = 24;
/// The rate falls along the training, down to this share of the initial one.
const FINAL_RATE: f64 = 0.01;
/// How many times the games are drawn again to find the margins of error.
const RESAMPLES: usize = 2000;

type Bytes = [u8; SAMPLE_BYTES];
type Row = [f32; HIDDEN];

/// SplitMix64.
fn random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn shuffle(order: &mut [u32], state: &mut u64) {
    for last in (1..order.len()).rev() {
        order.swap(last, (random(state) % (last as u64 + 1)) as usize);
    }
}

fn score(sample: &Bytes) -> i16 {
    i16::from_le_bytes([sample[24], sample[25]])
}

/// The result of the game for the side to move: 0, half or one point.
fn points(sample: &Bytes) -> f32 {
    f32::from(sample[26]) / 2.0
}

fn game(sample: &Bytes) -> u32 {
    u32::from_le_bytes([sample[28], sample[29], sample[30], sample[31]])
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

fn target(sample: &Bytes, scale: f32) -> f32 {
    let expected = sigmoid(f32::from(score(sample)) / scale);
    SCORE_SHARE * expected + (1.0 - SCORE_SHARE) * points(sample)
}

/// The inputs that are on, for the side to move and for the other one. Each
/// side sees its own pieces first and the board from its own end.
struct Inputs {
    views: [[u16; 32]; 2],
    count: usize,
}

fn inputs(sample: &Bytes) -> Inputs {
    let mut occupied = u64::from_le_bytes(sample[..8].try_into().expect("8 bytes"));
    let black_to_move = usize::from(sample[27]);
    let mut views = [[0; 32]; 2];
    let mut count = 0;
    while occupied != 0 {
        let square = occupied.trailing_zeros() as usize;
        occupied &= occupied - 1;
        let code = usize::from(sample[8 + count / 2] >> (count % 2 * 4) & 15);
        let (color, kind) = (code / 6, code % 6);
        for (view, inputs) in views.iter_mut().enumerate() {
            let side = view ^ black_to_move;
            let square = square ^ (side * 56);
            inputs[count] = ((color ^ side) * 384 + kind * 64 + square) as u16;
        }
        count += 1;
    }
    Inputs { views, count }
}

fn row(weights: &[f32], start: usize) -> &Row {
    weights[start..start + HIDDEN].try_into().expect("a row")
}

fn row_mut(weights: &mut [f32], start: usize) -> &mut Row {
    (&mut weights[start..start + HIDDEN])
        .try_into()
        .expect("a row")
}

/// The output of the network and the numbers of both views, limited to 0..1.
fn output(network: &[f32], inputs: &Inputs) -> (f32, [Row; 2]) {
    let mut views = [*row(network, BIASES); 2];
    let mut sums = [0.0f32; 8];
    for (side, view) in views.iter_mut().enumerate() {
        for &input in &inputs.views[side][..inputs.count] {
            let weights = row(network, usize::from(input) * HIDDEN);
            for (value, weight) in view.iter_mut().zip(weights) {
                *value += weight;
            }
        }
        let weights = row(network, OUTPUTS + side * HIDDEN);
        for (index, (value, weight)) in view.iter_mut().zip(weights).enumerate() {
            *value = value.clamp(0.0, 1.0);
            sums[index % 8] += *value * *value * weight;
        }
    }
    (network[OUTPUT_BIAS] + sums.iter().sum::<f32>(), views)
}

/// Adds the derivatives of the squared error of a sample to `gradient` and
/// returns the error.
fn learn(network: &[f32], sample: &Bytes, scale: f32, gradient: &mut [f32]) -> f32 {
    let inputs = inputs(sample);
    let (output, views) = output(network, &inputs);
    let expected = sigmoid(output);
    let error = expected - target(sample, scale);
    let slope = 2.0 * error * expected * (1.0 - expected);
    gradient[OUTPUT_BIAS] += slope;
    for (side, view) in views.iter().enumerate() {
        let start = OUTPUTS + side * HIDDEN;
        let weights = row(network, start);
        let mut slopes = [0.0; HIDDEN];
        for index in 0..HIDDEN {
            let value = view[index];
            // Outside of the limits, small changes make no difference.
            let inside = if value > 0.0 && value < 1.0 { 1.0 } else { 0.0 };
            slopes[index] = slope * weights[index] * 2.0 * value * inside;
        }
        for (sum, value) in row_mut(gradient, start).iter_mut().zip(view) {
            *sum += slope * value * value;
        }
        for (sum, slope) in row_mut(gradient, BIASES).iter_mut().zip(&slopes) {
            *sum += slope;
        }
        for &input in &inputs.views[side][..inputs.count] {
            let sums = row_mut(gradient, usize::from(input) * HIDDEN);
            for (sum, slope) in sums.iter_mut().zip(&slopes) {
                *sum += slope;
            }
        }
    }
    error * error
}

/// Runs `work` on every item, on all the threads.
fn on_all_threads<T: Send>(
    threads: usize,
    items: impl Iterator<Item = T> + Send,
    work: impl Fn(T) + Sync,
) {
    let items = Mutex::new(items);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let item = items.lock().expect("no thread should fail").next();
                    let Some(item) = item else { break };
                    work(item);
                }
            });
        }
    });
}

/// One part of a batch: its gradient and the sum of its errors.
struct Part {
    gradient: Vec<f32>,
    error: f64,
}

/// The Adam method: each weight moves by its average gradient divided by the
/// usual size of that gradient.
struct Trainer {
    network: Vec<f32>,
    mean: Vec<f32>,
    square: Vec<f32>,
    steps: i32,
    parts: Vec<Part>,
    threads: usize,
}

impl Trainer {
    fn new(seed: u64, threads: usize) -> Trainer {
        let mut state = seed;
        let mut network: Vec<f32> = (0..WEIGHTS)
            .map(|_| (random(&mut state) >> 40) as f32 / (1u64 << 24) as f32 * 0.2 - 0.1)
            .collect();
        network[OUTPUT_BIAS] = 0.0;
        let part = |_| Part {
            gradient: vec![0.0; WEIGHTS],
            error: 0.0,
        };
        Trainer {
            network,
            mean: vec![0.0; WEIGHTS],
            square: vec![0.0; WEIGHTS],
            steps: 0,
            parts: (0..PARTS).map(part).collect(),
            threads,
        }
    }

    /// Learns from a batch and returns the sum of the errors before that.
    fn step(&mut self, samples: &[Bytes], batch: &[u32], scale: f32, rate: f32) -> f64 {
        let network = &self.network;
        let size = batch.len().div_ceil(PARTS);
        let mut chunks = batch.chunks(size);
        let work = self.parts.iter_mut().map(|part| (part, chunks.next()));
        on_all_threads(self.threads, work, |(part, chunk)| {
            part.gradient.fill(0.0);
            part.error = 0.0;
            for &index in chunk.unwrap_or(&[]) {
                let sample = &samples[index as usize];
                part.error += f64::from(learn(network, sample, scale, &mut part.gradient));
            }
        });

        self.steps += 1;
        let mean_share = 1.0 - 0.9f64.powi(self.steps) as f32;
        let square_share = 1.0 - 0.999f64.powi(self.steps) as f32;
        let parts = &self.parts;
        const SLICE: usize = 8 * HIDDEN;
        let slices = (self.network.chunks_mut(SLICE))
            .zip(self.mean.chunks_mut(SLICE))
            .zip(self.square.chunks_mut(SLICE))
            .enumerate();
        on_all_threads(self.threads.min(4), slices, |(index, slices)| {
            let ((weights, means), squares) = slices;
            let mut sums = [0.0f32; SLICE];
            for part in parts {
                for (sum, value) in sums.iter_mut().zip(&part.gradient[index * SLICE..]) {
                    *sum += value;
                }
            }
            let values = weights.iter_mut().zip(means).zip(squares).zip(&sums);
            for (((weight, mean), square), sum) in values {
                let gradient = sum / batch.len() as f32;
                *mean = 0.9 * *mean + 0.1 * gradient;
                *square = 0.999 * *square + 0.001 * gradient * gradient;
                let size = (*square / square_share).sqrt() + 1e-8;
                *weight -= rate * (*mean / mean_share) / size;
            }
        });
        // The engine cannot store larger weights.
        let (rows, outputs) = self.network.split_at_mut(OUTPUTS);
        for (weights, limit) in [(rows, MAX_INPUT_WEIGHT), (outputs, MAX_OUTPUT_WEIGHT)] {
            for weight in weights {
                *weight = weight.clamp(-limit, limit);
            }
        }
        self.parts.iter().map(|part| part.error).sum()
    }
}

/// The error of each sample, in order.
fn errors(
    samples: &[Bytes],
    scale: f32,
    threads: usize,
    judge: impl Fn(&Bytes) -> f32 + Sync,
) -> Vec<f32> {
    let mut errors = vec![0.0; samples.len()];
    let chunks = errors.chunks_mut(4096).zip(samples.chunks(4096));
    on_all_threads(threads, chunks, |(errors, samples)| {
        for (error, sample) in errors.iter_mut().zip(samples) {
            *error = (judge(sample) - target(sample, scale)).powi(2);
        }
    });
    errors
}

fn mean(values: &[f32]) -> f64 {
    values.iter().map(|&value| f64::from(value)).sum::<f64>() / values.len() as f64
}

/// The scale that best turns scores, in centipawns, into the results of the
/// games. `scores` come with those results.
fn fit_scale(scores: impl Iterator<Item = (i32, f32)>) -> f32 {
    // How many times each score came up, the points and their squares.
    let mut counts = std::collections::BTreeMap::<i32, (f64, f64)>::new();
    for (score, points) in scores {
        let count = counts.entry(score).or_default();
        count.0 += 1.0;
        count.1 += f64::from(points);
    }
    let error = |scale: f64| -> f64 {
        let error = |(&score, &(games, points)): (&i32, &(f64, f64))| {
            let expected = 1.0 / (1.0 + (-f64::from(score) / scale).exp());
            // Leaves out the squares of the points, which never change.
            games * expected * expected - 2.0 * points * expected
        };
        counts.iter().map(error).sum()
    };
    let (mut low, mut high) = (20.0, 2000.0);
    while high - low > 0.01 {
        let (left, right) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
        if error(left) < error(right) {
            high = right;
        } else {
            low = left;
        }
    }
    ((low + high) / 2.0) as f32
}

fn position(sample: &Bytes) -> Position {
    let sample = Sample::from_bytes(sample).expect("a valid sample");
    let mut board = [None; 64];
    for (square, color, kind) in &sample.pieces {
        board[square.index()] = Some((*color, *kind));
    }
    let mut fen = String::new();
    for rank in (0..8).rev() {
        for piece in &board[rank * 8..rank * 8 + 8] {
            match piece {
                Some((Color::White, kind)) => fen.push(kind.letter().to_ascii_uppercase()),
                Some((Color::Black, kind)) => fen.push(kind.letter().to_ascii_lowercase()),
                None => fen.push('1'),
            }
        }
        fen.push(if rank == 0 { ' ' } else { '/' });
    }
    fen += match sample.side_to_move {
        Color::White => "w - - 0 1",
        Color::Black => "b - - 0 1",
    };
    fen.parse().expect("a valid position")
}

/// What the current version of the engine says, in centipawns.
fn current_evaluation(sample: &Bytes) -> i32 {
    engine_score(Network::current(), sample)
}

/// What the engine says with this network, in centipawns.
fn engine_score(network: &Network, sample: &Bytes) -> i32 {
    let position = position(sample);
    let mut judge = Judge::new(network);
    judge.start(&position);
    judge.evaluate(&position)
}

/// The average of `worse - better` with its 95% interval, drawing whole games.
fn advantage(samples: &[Bytes], worse: &[f32], better: &[f32], seed: u64) -> [f64; 3] {
    let mut games: Vec<(f64, f64)> = Vec::new();
    let mut last = None;
    for ((sample, worse), better) in samples.iter().zip(worse).zip(better) {
        if last != Some(game(sample)) {
            last = Some(game(sample));
            games.push((0.0, 0.0));
        }
        let sums = games.last_mut().expect("just added");
        sums.0 += f64::from(worse - better);
        sums.1 += 1.0;
    }
    let ratio = |(sum, count): (f64, f64)| sum / count;
    let add = |a: (f64, f64), b: (f64, f64)| (a.0 + b.0, a.1 + b.1);
    let mut state = seed;
    let mut draws: Vec<f64> = (0..RESAMPLES)
        .map(|_| {
            let draw = |_| games[(random(&mut state) % games.len() as u64) as usize];
            ratio((0..games.len()).map(draw).fold((0.0, 0.0), add))
        })
        .collect();
    draws.sort_by(f64::total_cmp);
    let all = ratio(games.iter().copied().fold((0.0, 0.0), add));
    [
        all,
        draws[RESAMPLES / 40],
        draws[RESAMPLES - 1 - RESAMPLES / 40],
    ]
}

/// Adds the samples of a folder to `training` and those of the games held out
/// to `held_out`. Works file by file, because all the samples may not fit in
/// the memory twice.
fn read_samples(folder: &Path, training: &mut Vec<Bytes>, held_out: &mut Vec<Bytes>) {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .expect("cannot read the samples")
        .map(|entry| entry.expect("cannot read the samples").path())
        .filter(|path| path.extension().is_some_and(|end| end == "bin"))
        .collect();
    assert!(!files.is_empty(), "no samples in {}", folder.display());
    files.sort();
    for file in files {
        let bytes = std::fs::read(&file).expect("cannot read the samples");
        let (samples, rest) = bytes.as_chunks::<SAMPLE_BYTES>();
        assert!(rest.is_empty(), "{} is not whole", file.display());
        for sample in samples {
            assert!(Sample::from_bytes(sample).is_some());
            if game(sample).is_multiple_of(HELD_OUT) {
                held_out.push(*sample);
            } else {
                training.push(*sample);
            }
        }
    }
}

/// The samples to learn from, of all the folders, and the ones that measure,
/// of the first folder only. The numbers of the games start again in each
/// folder, so mixing the held-out games would join different ones.
fn read_folders(folders: &[impl AsRef<Path>]) -> (Vec<Bytes>, Vec<Bytes>) {
    let (mut training, mut held_out) = (Vec::new(), Vec::new());
    for (index, folder) in folders.iter().enumerate() {
        let mut left_out = Vec::new();
        let held_out = if index == 0 {
            &mut held_out
        } else {
            &mut left_out
        };
        read_samples(folder.as_ref(), &mut training, held_out);
    }
    (training, held_out)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folders @ .., out, passes, rate, seed] = &args[..] else {
        panic!("usage: train <samples>... <output> <passes> <rate> <seed>");
    };
    assert!(!folders.is_empty(), "no folder of samples");
    let out = Path::new(out);
    let passes: usize = passes.parse().expect("passes must be a number");
    let rate: f64 = rate.parse().expect("the rate must be a number");
    let seed: u64 = seed.parse().expect("the seed must be a number");
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get());
    std::fs::create_dir_all(out).expect("cannot create the folder");
    let write = |name: &str, content: &[u8]| {
        std::fs::write(out.join(name), content).expect("cannot write to the folder");
    };

    let (training, held_out) = read_folders(folders);
    let scale = fit_scale(training.iter().map(|s| (score(s).into(), points(s))));

    // The current evaluation gets a scale of its own, so that it is not blamed
    // for being, say, too optimistic. It is fitted to the target, which is what
    // measures the errors: fitted to the results alone, a network would seem
    // better than itself.
    let step = training.len().div_ceil(1_000_000);
    let some = training.iter().step_by(step);
    let current_scale = fit_scale(some.map(|s| (current_evaluation(s), target(s, scale))));
    let current = errors(&held_out, scale, threads, |sample| {
        sigmoid(current_evaluation(sample) as f32 / current_scale)
    });
    println!(
        "{} samples to learn from, {} held out; scale {scale:.1}; \
         current evaluation: scale {current_scale:.1}, error {:.6}",
        training.len(),
        held_out.len(),
        mean(&current),
    );

    let mut trainer = Trainer::new(seed, threads);
    let mut log = std::fs::File::create(out.join("training.jsonl")).expect("cannot write");
    let mut order: Vec<u32> = (0..training.len() as u32).collect();
    let mut state = seed ^ 0x5DEE_CE66;
    let steps = (passes * training.len().div_ceil(BATCH)) as f64;
    let judged = |network: &[f32]| {
        errors(&held_out, scale, threads, |sample| {
            sigmoid(output(network, &inputs(sample)).0)
        })
    };
    for pass in 1..=passes {
        let start = Instant::now();
        shuffle(&mut order, &mut state);
        let mut error = 0.0;
        let mut now = rate;
        for batch in order.chunks(BATCH) {
            let done = f64::from(trainer.steps) / steps;
            let wave = (1.0 + (std::f64::consts::PI * done).cos()) / 2.0;
            now = rate * (FINAL_RATE + (1.0 - FINAL_RATE) * wave);
            error += trainer.step(&training, batch, scale, now as f32);
        }
        let seconds = start.elapsed().as_secs_f64();
        let line = format!(
            "{{\"pass\": {pass}, \"passes\": {passes}, \"seconds\": {seconds:.2}, \
             \"samples\": {}, \"rate\": {now:.8}, \"training\": {:.6}, \"held_out\": {:.6}, \
             \"current\": {:.6}}}",
            training.len(),
            error / training.len() as f64,
            mean(&judged(&trainer.network)),
            mean(&current),
        );
        writeln!(log, "{line}").expect("cannot write to the folder");
        println!("{line}");
    }

    let bytes: Vec<u8> = trainer
        .network
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    write("network.f32", &bytes);
    // Read from its own file, so that the numbers below are the engine's.
    write(
        "network.bin",
        &Network::rounded(&trainer.network, scale).to_bytes(),
    );
    let file = std::fs::read(out.join("network.bin")).expect("just written");
    let engine = Network::from_bytes(&file).expect("just written");
    let differences: Vec<f32> = held_out
        .iter()
        .map(|sample| {
            let trained = output(&trainer.network, &inputs(sample)).0 * scale;
            (engine_score(&engine, sample) as f32 - trained).abs()
        })
        .collect();
    let largest = differences.iter().copied().fold(0.0, f32::max);
    let trained = mean(&judged(&trainer.network));
    let network = errors(&held_out, scale, threads, |sample| {
        sigmoid(engine_score(&engine, sample) as f32 / scale)
    });
    let [gain, low, high] = advantage(&held_out, &current, &network, seed);
    let result = format!(
        "{{\n  \"passes\": {passes},\n  \"rate\": {rate},\n  \"seed\": {seed},\n  \
         \"training_samples\": {},\n  \"held_out_samples\": {},\n  \"scale\": {scale:.2},\n  \
         \"current_scale\": {current_scale:.2},\n  \"current_error\": {:.6},\n  \
         \"network_error\": {:.6},\n  \"error_before_rounding\": {trained:.6},\n  \
         \"rounding_centipawns\": {{\"average\": {:.2}, \"largest\": {largest:.1}}},\n  \"advantage\": {gain:.6},\n  \
         \"interval\": [{low:.6}, {high:.6}]\n}}\n",
        training.len(),
        held_out.len(),
        mean(&current),
        mean(&network),
        mean(&differences),
    );
    write("result.json", result.as_bytes());
    print!("{result}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use lbf_chess::sample::Outcome;

    const FENS: [&str; 4] = [
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R b KQkq - 0 1",
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        "8/8/4k3/8/2Q5/4K3/8/3r4 b - - 0 60",
    ];

    fn sample(fen: &str, score: i16, outcome: Outcome, game: u32) -> Bytes {
        Sample::new(&fen.parse().unwrap(), score, outcome, game).to_bytes()
    }

    fn samples() -> Vec<Bytes> {
        let outcomes = [Outcome::Win, Outcome::Draw, Outcome::Loss, Outcome::Win];
        let cases = FENS.iter().zip([150, 0, -80, -600]).zip(outcomes);
        cases
            .map(|((fen, score), outcome)| sample(fen, score, outcome, 1))
            .collect()
    }

    fn total_error(network: &[f32], samples: &[Bytes]) -> f64 {
        let error = |s: &Bytes| {
            let expected = 1.0 / (1.0 + (-f64::from(output(network, &inputs(s)).0)).exp());
            (expected - f64::from(target(s, 200.0))).powi(2)
        };
        samples.iter().map(error).sum()
    }

    #[test]
    fn both_colors_see_the_same() {
        let white = sample("4k3/8/8/8/8/8/P7/4K2R w - - 0 1", 0, Outcome::Draw, 0);
        let black = sample("4k2r/p7/8/8/8/8/8/4K3 b - - 0 1", 0, Outcome::Draw, 0);
        for view in 0..2 {
            let sorted = |sample| {
                let inputs = inputs(sample);
                let mut view = inputs.views[view][..inputs.count].to_vec();
                view.sort();
                view
            };
            assert_eq!(sorted(&white), sorted(&black));
        }
        // Pawn on a2, rook on h1 and king on e1 are the mover's; king on e8 is not.
        let own = inputs(&white).views[0];
        assert_eq!(own[..4], [5 * 64 + 4, 3 * 64 + 7, 8, 384 + 5 * 64 + 60]);
    }

    #[test]
    fn gradients_equal_a_direct_measurement() {
        let network = Trainer::new(7, 1).network;
        let samples = samples();
        let mut gradient = vec![0.0; WEIGHTS];
        for sample in &samples {
            learn(&network, sample, 200.0, &mut gradient);
        }
        // Moves the weights of one part a little, each in its own direction.
        let parts = [
            0..BIASES,
            BIASES..OUTPUTS,
            OUTPUTS..OUTPUT_BIAS,
            OUTPUT_BIAS..WEIGHTS,
        ];
        for part in parts {
            let step = if part.start == 0 { 1e-4 } else { 1e-3 };
            let moved = |sign: f32| {
                let mut moved = network.clone();
                for index in part.clone() {
                    moved[index] += sign * step * gradient[index].signum();
                }
                total_error(&moved, &samples)
            };
            let measured = (moved(1.0) - moved(-1.0)) / (2.0 * f64::from(step));
            let expected: f64 = gradient[part.clone()]
                .iter()
                .map(|g| f64::from(g.abs()))
                .sum();
            let difference = (measured - expected).abs() / expected;
            assert!(difference < 0.01, "{part:?}: {measured} and {expected}");
        }
    }

    #[test]
    fn training_learns_and_does_not_depend_on_threads() {
        let samples = samples();
        let batch: Vec<u32> = (0..100).map(|index| index % 4).collect();
        let run = |threads| {
            let mut trainer = Trainer::new(1, threads);
            let first = trainer.step(&samples, &batch, 200.0, 0.001);
            for _ in 0..60 {
                trainer.step(&samples, &batch, 200.0, 0.001);
            }
            let last = trainer.step(&samples, &batch, 200.0, 0.001);
            assert!(last < first / 100.0, "{first} to {last}");
            trainer.network
        };
        assert_eq!(run(1), run(5));
    }

    #[test]
    fn scale_is_found_from_the_results() {
        let scores = (-800..=800).map(|score| (score, sigmoid(score as f32 / 250.0)));
        assert!((fit_scale(scores) - 250.0).abs() < 0.1);
    }

    #[test]
    fn current_evaluation_is_the_one_of_the_engine() {
        for fen in FENS {
            let position: Position = fen.parse().unwrap();
            let mut judge = Judge::new(Network::current());
            judge.start(&position);
            let expected = judge.evaluate(&position);
            assert_eq!(
                current_evaluation(&sample(fen, 0, Outcome::Draw, 0)),
                expected
            );
        }
    }

    #[test]
    fn only_the_first_folder_measures() {
        let root = std::env::temp_dir().join(format!("lbf-train-{}", std::process::id()));
        let folders = [root.join("new"), root.join("old")];
        // Both folders have games 0 to 40; the score tells them apart.
        for (score, folder) in [1, 2].into_iter().zip(&folders) {
            std::fs::create_dir_all(folder).unwrap();
            let games = (0..=40).flat_map(|game| sample(FENS[1], score, Outcome::Draw, game));
            std::fs::write(
                folder.join("samples-0000000.bin"),
                games.collect::<Vec<_>>(),
            )
            .unwrap();
        }
        let both = read_folders(&folders);
        let one = read_folders(&folders[..1]);
        std::fs::remove_dir_all(&root).unwrap();

        let list = |samples: &[Bytes]| -> Vec<(i16, u32)> {
            samples.iter().map(|s| (score(s), game(s))).collect()
        };
        assert_eq!(list(&both.1), [(1, 0), (1, 20), (1, 40)]);
        assert_eq!(both.1, one.1);
        let learned = |score| (0..=40).filter(|g| g % 20 != 0).map(move |g| (score, g));
        assert_eq!(list(&one.0), learned(1).collect::<Vec<_>>());
        assert_eq!(
            list(&both.0),
            learned(1).chain(learned(2)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn margins_come_from_whole_games() {
        let position = |game| sample(FENS[1], 0, Outcome::Draw, game);
        let samples: Vec<Bytes> = (0..400).map(|n| position(n / 4)).collect();
        let worse: Vec<f32> = (0..400)
            .map(|n| if n / 4 % 2 == 0 { 0.3 } else { 0.1 })
            .collect();
        let [middle, low, high] = advantage(&samples, &worse, &vec![0.1; 400], 1);
        assert!((middle - 0.1).abs() < 1e-6);
        // The deviation of the average of 100 games is 0.01.
        assert!((0.075..0.085).contains(&low) && (0.115..0.125).contains(&high));
    }
}
