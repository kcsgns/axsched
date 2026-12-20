//! Single CPU, all jobs arrive at tick zero, no I/O or switch cost.
use axsched::{BaseScheduler, DynamicRRScheduler, FifoScheduler, FifoTask, RRScheduler, RRTask};
use std::{hint::black_box, sync::Arc, time::Instant};

#[derive(Debug, PartialEq)]
struct ResultRow {
    trace: String,
    wait: usize,
    turnaround: usize,
    response: usize,
    switches: usize,
}

fn simulate<S: BaseScheduler>(
    mut s: S,
    bursts: &[usize],
    make: impl Fn(usize) -> S::SchedItem,
    id: impl Fn(&S::SchedItem) -> usize,
) -> ResultRow {
    assert!(!bursts.is_empty() && bursts.len() <= 26 && bursts.iter().all(|&b| b > 0));
    s.init();
    for i in 0..bursts.len() {
        s.add_task(make(i));
    }
    let mut left = bursts.to_vec();
    let mut time = 0;
    let mut last = None;
    let mut row = ResultRow {
        trace: String::new(),
        wait: 0,
        turnaround: 0,
        response: 0,
        switches: 0,
    };
    while let Some(task) = s.pick_next_task() {
        let i = id(&task);
        if last.is_some() && last != Some(i) {
            row.switches += 1;
        }
        last = Some(i);
        if left[i] == bursts[i] {
            row.response += time;
        }
        loop {
            row.trace.push((b'A' + i as u8) as char);
            time += 1;
            left[i] -= 1;
            let expired = s.task_tick(&task);
            if left[i] == 0 {
                row.turnaround += time;
                row.wait += time - bursts[i];
                break;
            }
            if expired {
                s.put_prev_task(task, true);
                break;
            }
        }
    }
    assert_eq!(time, bursts.iter().sum::<usize>());
    assert!(left.iter().all(|&n| n == 0));
    row
}

fn compare(bursts: &[usize]) -> [ResultRow; 3] {
    [
        simulate(
            FifoScheduler::new(),
            bursts,
            |i| Arc::new(FifoTask::new(i)),
            |t| *t.inner(),
        ),
        simulate(
            RRScheduler::<_, 2>::new(),
            bursts,
            |i| Arc::new(RRTask::new(i)),
            |t| *t.inner(),
        ),
        simulate(
            DynamicRRScheduler::<_, 6>::new(),
            bursts,
            |i| Arc::new(RRTask::new(i)),
            |t| *t.inner(),
        ),
    ]
}

// Measure a common operation, independent of simulated CPU demand.
fn yield_ns<S: BaseScheduler>(mut s: S, make: impl Fn(usize) -> S::SchedItem) -> f64 {
    s.init();
    for i in 0..8 {
        s.add_task(make(i));
    }
    let mut samples = [0.; 9];
    const N: usize = 500_000;
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..N {
            let t = black_box(&mut s).pick_next_task().unwrap();
            s.put_prev_task(t, false);
        }
        *sample = start.elapsed().as_nanos() as f64 / N as f64;
    }
    samples.sort_by(f64::total_cmp);
    samples[4]
}

fn main() {
    println!("workload,policy,wait,turnaround,response,switches,trace");
    for (name, bursts) in [
        ("demo", &[6, 4, 2][..]),
        ("pair", &[20, 20]),
        ("mixed", &[20, 1, 2, 3, 4, 5, 6, 7]),
        ("equal", &[8; 8]),
    ] {
        let n = bursts.len() as f64;
        for (policy, r) in ["FIFO", "RR2", "Dynamic6"].into_iter().zip(compare(bursts)) {
            println!(
                "{name},{policy},{:.3},{:.3},{:.3},{},{}",
                r.wait as f64 / n,
                r.turnaround as f64 / n,
                r.response as f64 / n,
                r.switches,
                r.trace
            );
        }
    }
    eprintln!("median ns/yield (8 tasks, 9 x 500000 iterations)");
    eprintln!(
        "FIFO {:.2}",
        yield_ns(FifoScheduler::new(), |i| Arc::new(FifoTask::new(i)))
    );
    eprintln!(
        "RR2 {:.2}",
        yield_ns(RRScheduler::<_, 2>::new(), |i| Arc::new(RRTask::new(i)))
    );
    eprintln!(
        "Dynamic6 {:.2}",
        yield_ns(DynamicRRScheduler::<_, 6>::new(), |i| Arc::new(
            RRTask::new(i)
        ))
    );
}

#[test]
fn demo_trace_and_totals() {
    let [fifo, rr, dynamic] = compare(&[6, 4, 2]);
    assert_eq!(
        fifo,
        ResultRow {
            trace: "AAAAAABBBBCC".into(),
            wait: 16,
            turnaround: 28,
            response: 16,
            switches: 2
        }
    );
    assert_eq!(
        rr,
        ResultRow {
            trace: "AABBCCAABBAA".into(),
            wait: 16,
            turnaround: 28,
            response: 6,
            switches: 5
        }
    );
    assert_eq!(
        dynamic,
        ResultRow {
            trace: "AABBCCAAABBA".into(),
            wait: 17,
            turnaround: 29,
            response: 6,
            switches: 5
        }
    );
}
