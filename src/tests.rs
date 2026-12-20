macro_rules! def_test_sched {
    ($name: ident, $scheduler: ty, $task: ty) => {
        mod $name {
            use crate::*;
            use alloc::sync::Arc;

            #[test]
            fn test_sched() {
                const NUM_TASKS: usize = 11;

                let mut scheduler = <$scheduler>::new();
                for i in 0..NUM_TASKS {
                    scheduler.add_task(Arc::new(<$task>::new(i)));
                }

                for i in 0..NUM_TASKS * 10 - 1 {
                    let next = scheduler.pick_next_task().unwrap();
                    assert_eq!(*next.inner(), i % NUM_TASKS);
                    // pass a tick to ensure the order of tasks
                    scheduler.task_tick(&next);
                    scheduler.put_prev_task(next, false);
                }

                let mut n = 0;
                while scheduler.pick_next_task().is_some() {
                    n += 1;
                }
                assert_eq!(n, NUM_TASKS);
            }

            #[test]
            fn bench_yield() {
                const NUM_TASKS: usize = 1_000_000;
                const COUNT: usize = NUM_TASKS * 3;

                let mut scheduler = <$scheduler>::new();
                for i in 0..NUM_TASKS {
                    scheduler.add_task(Arc::new(<$task>::new(i)));
                }

                let t0 = std::time::Instant::now();
                for _ in 0..COUNT {
                    let next = scheduler.pick_next_task().unwrap();
                    scheduler.put_prev_task(next, false);
                }
                let t1 = std::time::Instant::now();
                println!(
                    "  {}: task yield speed: {:?}/task",
                    stringify!($scheduler),
                    (t1 - t0) / (COUNT as u32)
                );
            }

            #[test]
            fn bench_remove() {
                const NUM_TASKS: usize = 10_000;

                let mut scheduler = <$scheduler>::new();
                let mut tasks = Vec::new();
                for i in 0..NUM_TASKS {
                    let t = Arc::new(<$task>::new(i));
                    tasks.push(t.clone());
                    scheduler.add_task(t);
                }

                let t0 = std::time::Instant::now();
                for i in (0..NUM_TASKS).rev() {
                    let t = scheduler.remove_task(&tasks[i]).unwrap();
                    assert_eq!(*t.inner(), i);
                }
                let t1 = std::time::Instant::now();
                println!(
                    "  {}: task remove speed: {:?}/task",
                    stringify!($scheduler),
                    (t1 - t0) / (NUM_TASKS as u32)
                );
            }
        }
    };
}

def_test_sched!(fifo, FifoScheduler::<usize>, FifoTask::<usize>);
def_test_sched!(rr, RRScheduler::<usize, 5>, RRTask::<usize, 5>);
def_test_sched!(cfs, CFScheduler::<usize>, CFSTask::<usize>);

use crate::*;
use alloc::sync::Arc;

#[test]
fn fifo_ticks_do_not_preempt() {
    let mut s = FifoScheduler::new();
    assert!(s.pick_next_task().is_none());
    s.add_task(Arc::new(FifoTask::new(1)));
    s.add_task(Arc::new(FifoTask::new(2)));
    let a = s.pick_next_task().unwrap();
    for _ in 0..10 {
        assert!(!s.task_tick(&a));
    }
    s.put_prev_task(a, false);
    assert_eq!(*s.pick_next_task().unwrap().inner(), 2);
}

fn check_slice<S: BaseScheduler>(s: &mut S, task: &S::SchedItem, ticks: usize) {
    for i in 1..=ticks {
        assert_eq!(s.task_tick(task), i == ticks);
    }
}

#[test]
fn fixed_rr_expires_and_resets() {
    let mut s = RRScheduler::<_, 2>::new();
    s.add_task(Arc::new(RRTask::new(1)));
    s.add_task(Arc::new(RRTask::new(2)));
    let a = s.pick_next_task().unwrap();
    check_slice(&mut s, &a, 2);
    s.put_prev_task(a, true);
    assert_eq!(*s.pick_next_task().unwrap().inner(), 2);
    let a = s.pick_next_task().unwrap();
    check_slice(&mut s, &a, 2);
}

#[test]
fn dynamic_preemption_yield_and_removal() {
    let mut s = DynamicRRScheduler::<_, 5>::new();
    assert!(s.pick_next_task().is_none());
    let b = Arc::new(RRTask::new(2));
    s.add_task(Arc::new(RRTask::new(1)));
    s.add_task(b.clone());
    let a = s.pick_next_task().unwrap();
    assert!(!s.task_tick(&a)); // ceil(5/2) - 1 = 2
    s.put_prev_task(a, true);
    let a = s.pick_next_task().unwrap();
    assert_eq!(*a.inner(), 1);
    check_slice(&mut s, &a, 2);
    s.put_prev_task(a, true);
    let next = s.pick_next_task().unwrap();
    assert!(Arc::ptr_eq(&b, &next));
    assert!(!s.task_tick(&next));
    s.put_prev_task(next, false);
    let a = s.pick_next_task().unwrap();
    assert_eq!(*a.inner(), 1);
    s.put_prev_task(a.clone(), false);
    s.remove_task(&a).unwrap();
    let next = s.pick_next_task().unwrap();
    check_slice(&mut s, &next, 5);
    assert!(s.pick_next_task().is_none());
}

#[test]
fn dynamic_minimum_one_tick() {
    let mut s = DynamicRRScheduler::<_, 2>::new();
    for id in 0..3 {
        s.add_task(Arc::new(RRTask::new(id)));
    }
    for id in 0..9 {
        let t = s.pick_next_task().unwrap();
        assert_eq!(*t.inner(), id % 3);
        check_slice(&mut s, &t, 1);
        s.put_prev_task(t, true);
    }
}
