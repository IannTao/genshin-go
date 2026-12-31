//! UI-free automatic sign-in scheduler shared by community and game sign-in.
//!
//! The scheduler drives a small driver interface: it owns clock transitions,
//! the one-second tick, the immediate startup check, timeout retry backoff, and
//! generation validation. Each driver keeps its own persistence, automatic
//! switch, and risk-control pause policy.

use crate::sign_in::{Clock, Failure};
use std::{future::Future, pin::Pin, time::Duration};

/// Delay between sign-in scheduler clock samples.
pub(crate) const TICK_INTERVAL: Duration = Duration::from_secs(1);
/// Cumulative suspend growth that counts as a system wake-up.
pub(crate) const RESUME_THRESHOLD: Duration = Duration::from_secs(1);
/// Backoff delays after the first and second timed-out sign-in attempts.
pub(crate) const TIMEOUT_RETRY_DELAYS: [Duration; 2] =
    [Duration::from_secs(1), Duration::from_secs(2)];

/// Future returned by one sign-in attempt through the driver.
pub(crate) type DriverFuture<T> = Pin<Box<dyn Future<Output = Result<T, Failure>>>>;

/// Describes one planned sign-in check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CheckPlan {
    /// Beijing day whose sign-in is being checked.
    pub day: u64,
    /// Whether the driver permits submitting an unsigned day.
    pub allow_submission: bool,
    /// Whether timeout retries follow the driver's automatic switch policy.
    pub automatic: bool,
}

/// Describes one clock transition observed by the scheduler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TickTransition {
    /// Current Beijing day after the transition.
    pub day: u64,
    /// Whether the Beijing day changed since the previous sample.
    pub new_day: bool,
    /// Whether the system resume threshold was crossed since the previous sample.
    pub resumed: bool,
}

/// Describes why the scheduler considers a check eligible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SchedulerTrigger {
    /// The first check immediately after the session started.
    Startup,
    /// A one-second tick observed by the scheduler.
    Tick {
        /// Whether the Beijing day changed on this tick.
        new_day: bool,
        /// Whether the system resumed from sleep on this tick.
        resumed: bool,
        /// Whether the user requested a manual retry.
        manual: bool,
    },
}

impl SchedulerTrigger {
    /// Reports whether the first check after startup is due.
    pub(crate) const fn startup(self) -> bool {
        matches!(self, Self::Startup)
    }

    /// Reports whether the Beijing day changed on this tick.
    pub(crate) const fn new_day(self) -> bool {
        matches!(self, Self::Tick { new_day: true, .. })
    }

    /// Reports whether the system resumed from sleep on this tick.
    pub(crate) const fn resumed(self) -> bool {
        matches!(self, Self::Tick { resumed: true, .. })
    }

    /// Reports whether the user requested a manual retry.
    pub(crate) const fn manual(self) -> bool {
        matches!(self, Self::Tick { manual: true, .. })
    }
}

/// Identifies one started check so stale completions can be discarded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CheckToken {
    generation: u64,
    day: u64,
}

/// Classifies whether a completed check may still write back its result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResultFreshness {
    Current,
    DayChanged,
    Superseded,
}

/// Tracks clock transitions and generations for one automatic sign-in session.
struct SignInScheduler {
    previous: Clock,
    generation: u64,
}

impl SignInScheduler {
    fn new(initial: Clock) -> Self {
        Self {
            previous: initial,
            generation: 0,
        }
    }

    fn tick(&mut self, now: Clock) -> TickTransition {
        let new_day = now.day != self.previous.day;
        let resumed = now.suspended.saturating_sub(self.previous.suspended) >= RESUME_THRESHOLD;
        if new_day {
            self.generation = self.generation.wrapping_add(1);
        }
        if resumed {
            self.previous.suspended = now.suspended;
        }
        self.previous.day = now.day;
        TickTransition {
            day: now.day,
            new_day,
            resumed,
        }
    }

    fn begin_check(&mut self, day: u64) -> CheckToken {
        self.generation = self.generation.wrapping_add(1);
        CheckToken {
            generation: self.generation,
            day,
        }
    }

    fn is_current(&self, token: CheckToken) -> bool {
        token.generation == self.generation && token.day == self.previous.day
    }

    fn classify_result(&mut self, token: CheckToken, observed: Option<Clock>) -> ResultFreshness {
        if !self.is_current(token) {
            return ResultFreshness::Superseded;
        }
        match observed {
            Some(now) if now.day == token.day => ResultFreshness::Current,
            Some(_) => {
                self.generation = self.generation.wrapping_add(1);
                ResultFreshness::DayChanged
            }
            None => ResultFreshness::Superseded,
        }
    }
}

/// Business hooks implemented by each sign-in feature for the shared scheduler.
pub(crate) trait SignInDriver {
    /// Result produced by a successful check.
    type Result;

    /// Samples the shared sign-in clock.
    fn clock(&self) -> Option<Clock>;

    /// Waits for one tick or timeout retry delay.
    fn sleep(&self, duration: Duration) -> Pin<Box<dyn Future<Output = ()>>>;

    /// Reports whether this session still owns the visible sign-in state.
    fn is_active(&self) -> bool;

    /// Plans the immediate check after startup, if one is due.
    fn on_start(&mut self, now: Clock) -> Option<CheckPlan>;

    /// Applies a day rollover or resume transition to the driver's own state.
    fn on_tick(&mut self, now: Clock, transition: TickTransition);

    /// Consumes a manual retry request for `day` and reports whether it is actionable.
    fn take_manual(&mut self, day: u64) -> bool;

    /// Decides whether this tick should run a check and prepares pending UI state.
    fn plan_check(&mut self, now: Clock, trigger: SchedulerTrigger) -> Option<CheckPlan>;

    /// Performs one request attempt for `plan`.
    fn attempt(&mut self, plan: CheckPlan) -> DriverFuture<Self::Result>;

    /// Reports whether timeout retry is still allowed by the driver's own policy.
    fn timeout_retry_allowed(&self, plan: CheckPlan) -> bool;

    /// Applies a fresh result to the driver's own state.
    fn apply_result(&mut self, plan: CheckPlan, result: Result<Self::Result, Failure>);

    /// Applies an authorization or verification pause observed after a Beijing day change.
    fn apply_blocking(&mut self, plan: CheckPlan, failure: Failure);

    /// Clears transient in-progress state when a check produces no applicable result.
    fn cancel_check(&mut self, plan: CheckPlan);
}

/// Runs one automatic sign-in session until the clock disappears or the driver becomes inactive.
pub(crate) async fn run_sign_in<D: SignInDriver>(mut driver: D) {
    let Some(initial) = driver.clock() else {
        return;
    };
    if !driver.is_active() {
        return;
    }
    let mut scheduler = SignInScheduler::new(initial);
    if let Some(plan) = driver.on_start(initial) {
        if !driver.is_active() {
            return;
        }
        let token = scheduler.begin_check(plan.day);
        execute_check(&mut driver, &mut scheduler, plan, token).await;
    }
    loop {
        if !driver.is_active() {
            return;
        }
        driver.sleep(TICK_INTERVAL).await;
        if !driver.is_active() {
            return;
        }
        let Some(now) = driver.clock() else {
            return;
        };
        let transition = scheduler.tick(now);
        driver.on_tick(now, transition);
        let manual = driver.take_manual(now.day);
        let trigger = SchedulerTrigger::Tick {
            new_day: transition.new_day,
            resumed: transition.resumed,
            manual,
        };
        if let Some(plan) = driver.plan_check(now, trigger) {
            if !driver.is_active() {
                return;
            }
            let token = scheduler.begin_check(plan.day);
            execute_check(&mut driver, &mut scheduler, plan, token).await;
        }
    }
}

async fn execute_check<D: SignInDriver>(
    driver: &mut D,
    scheduler: &mut SignInScheduler,
    plan: CheckPlan,
    token: CheckToken,
) {
    let mut retry_index = 0;
    let result = loop {
        let attempt = driver.attempt(plan).await;
        match attempt {
            Err(Failure::Timeout) if retry_index < TIMEOUT_RETRY_DELAYS.len() => {
                if !driver.is_active() {
                    return;
                }
                if !driver.timeout_retry_allowed(plan) {
                    break Err(Failure::Timeout);
                }
                let delay = TIMEOUT_RETRY_DELAYS[retry_index];
                driver.sleep(delay).await;
                retry_index += 1;
                if !driver.is_active() {
                    return;
                }
                let Some(now) = driver.clock() else {
                    driver.cancel_check(plan);
                    return;
                };
                if now.day != plan.day || !scheduler.is_current(token) {
                    driver.cancel_check(plan);
                    return;
                }
                if !driver.timeout_retry_allowed(plan) {
                    break Err(Failure::Timeout);
                }
            }
            other => break other,
        }
    };
    if !driver.is_active() {
        return;
    }
    let observed = driver.clock();
    match scheduler.classify_result(token, observed) {
        ResultFreshness::Current => driver.apply_result(plan, result),
        ResultFreshness::DayChanged => match result {
            Err(failure @ (Failure::Authorization(_) | Failure::Verification(_))) => {
                driver.apply_blocking(plan, failure);
            }
            _ => driver.cancel_check(plan),
        },
        ResultFreshness::Superseded => driver.cancel_check(plan),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum SleepAction {
        Nothing,
        SetDay(u64),
        Resume(Duration),
        DisableRetry,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Event {
        Started(u64),
        Attempt(u64, Duration),
        Slept(Duration),
        Ticked {
            day: u64,
            new_day: bool,
            resumed: bool,
        },
        Applied(u64, Result<String, Failure>),
        AppliedBlocking(u64, Failure),
        Cancelled(u64),
    }

    struct World {
        day: u64,
        suspended: Duration,
        time: Duration,
        active: bool,
        planned: u32,
        max_checks: u32,
        finished: u32,
        retry_allowed: bool,
        results: VecDeque<Result<String, Failure>>,
        sleeps: VecDeque<SleepAction>,
        advance_day_on_attempt: bool,
        events: Vec<Event>,
    }

    impl World {
        fn new(max_checks: u32) -> Self {
            Self {
                day: 1,
                suspended: Duration::ZERO,
                time: Duration::ZERO,
                active: true,
                planned: 0,
                max_checks,
                finished: 0,
                retry_allowed: true,
                results: VecDeque::from([Ok("signed".into())]),
                sleeps: VecDeque::new(),
                advance_day_on_attempt: false,
                events: Vec::new(),
            }
        }

        fn finish_check(&mut self) {
            self.finished += 1;
            if self.finished >= self.max_checks {
                self.active = false;
            }
        }
    }

    struct VirtualDriver {
        world: Rc<RefCell<World>>,
    }

    impl VirtualDriver {
        fn new(world: World) -> (Self, Rc<RefCell<World>>) {
            let world = Rc::new(RefCell::new(world));
            (
                Self {
                    world: Rc::clone(&world),
                },
                world,
            )
        }
    }

    impl SignInDriver for VirtualDriver {
        type Result = String;

        fn clock(&self) -> Option<Clock> {
            let world = self.world.borrow();
            Some(Clock {
                day: world.day,
                suspended: world.suspended,
            })
        }

        fn sleep(&self, duration: Duration) -> Pin<Box<dyn Future<Output = ()>>> {
            let world = Rc::clone(&self.world);
            Box::pin(async move {
                let mut world = world.borrow_mut();
                world.time += duration;
                world.events.push(Event::Slept(duration));
                let action = world.sleeps.pop_front().unwrap_or(SleepAction::Nothing);
                match action {
                    SleepAction::Nothing => {}
                    SleepAction::SetDay(day) => world.day = day,
                    SleepAction::Resume(delta) => world.suspended += delta,
                    SleepAction::DisableRetry => world.retry_allowed = false,
                }
            })
        }

        fn is_active(&self) -> bool {
            self.world.borrow().active
        }

        fn on_start(&mut self, now: Clock) -> Option<CheckPlan> {
            let mut world = self.world.borrow_mut();
            world.events.push(Event::Started(now.day));
            if world.planned >= world.max_checks || !world.active {
                return None;
            }
            world.planned += 1;
            Some(CheckPlan {
                day: now.day,
                allow_submission: true,
                automatic: true,
            })
        }

        fn on_tick(&mut self, now: Clock, transition: TickTransition) {
            self.world.borrow_mut().events.push(Event::Ticked {
                day: now.day,
                new_day: transition.new_day,
                resumed: transition.resumed,
            });
        }

        fn take_manual(&mut self, _day: u64) -> bool {
            false
        }

        fn plan_check(&mut self, now: Clock, trigger: SchedulerTrigger) -> Option<CheckPlan> {
            if !(trigger.new_day() || trigger.resumed() || trigger.manual()) {
                return None;
            }
            let mut world = self.world.borrow_mut();
            if world.planned >= world.max_checks || !world.active {
                return None;
            }
            world.planned += 1;
            Some(CheckPlan {
                day: now.day,
                allow_submission: true,
                automatic: !trigger.manual(),
            })
        }

        fn attempt(&mut self, plan: CheckPlan) -> DriverFuture<String> {
            let world = Rc::clone(&self.world);
            Box::pin(async move {
                let mut world = world.borrow_mut();
                let time = world.time;
                world.events.push(Event::Attempt(plan.day, time));
                let result = world
                    .results
                    .pop_front()
                    .unwrap_or_else(|| Ok("signed".into()));
                if world.advance_day_on_attempt {
                    world.day += 1;
                }
                result
            })
        }

        fn timeout_retry_allowed(&self, _plan: CheckPlan) -> bool {
            self.world.borrow().retry_allowed
        }

        fn apply_result(&mut self, plan: CheckPlan, result: Result<String, Failure>) {
            let mut world = self.world.borrow_mut();
            world.events.push(Event::Applied(plan.day, result));
            world.finish_check();
        }

        fn apply_blocking(&mut self, plan: CheckPlan, failure: Failure) {
            let mut world = self.world.borrow_mut();
            world.events.push(Event::AppliedBlocking(plan.day, failure));
            world.finish_check();
        }

        fn cancel_check(&mut self, plan: CheckPlan) {
            let mut world = self.world.borrow_mut();
            world.events.push(Event::Cancelled(plan.day));
            world.finish_check();
        }
    }

    #[tokio::test]
    async fn first_check_runs_immediately_before_the_first_tick() {
        let world = World::new(1);
        let (driver, world) = VirtualDriver::new(world);
        run_sign_in(driver).await;

        let events = &world.borrow().events;
        assert_eq!(events.first(), Some(&Event::Started(1)));
        let Some(attempt_index) = events
            .iter()
            .position(|event| matches!(event, Event::Attempt(1, time) if *time == Duration::ZERO))
        else {
            panic!("startup check must run immediately at time zero: {events:?}");
        };
        assert_eq!(
            events.get(attempt_index + 1),
            Some(&Event::Applied(1, Ok("signed".into())))
        );
        assert!(
            !events[..attempt_index]
                .iter()
                .any(|event| matches!(event, Event::Slept(_))),
            "startup check must precede the first tick sleep: {events:?}"
        );
    }

    #[tokio::test]
    async fn beijing_day_change_triggers_a_new_check_and_detects_day_transition() {
        let mut world = World::new(2);
        world.sleeps.push_back(SleepAction::SetDay(2));
        let (driver, world) = VirtualDriver::new(world);
        run_sign_in(driver).await;

        let world = world.borrow();
        assert_eq!(
            world.events,
            vec![
                Event::Started(1),
                Event::Attempt(1, Duration::ZERO),
                Event::Applied(1, Ok("signed".into())),
                Event::Slept(TICK_INTERVAL),
                Event::Ticked {
                    day: 2,
                    new_day: true,
                    resumed: false,
                },
                Event::Attempt(2, Duration::from_secs(1)),
                Event::Applied(2, Ok("signed".into())),
            ]
        );
    }

    #[tokio::test]
    async fn system_resume_triggers_a_check_only_after_the_resume_threshold() {
        let mut world = World::new(2);
        world.sleeps.push_back(SleepAction::Nothing);
        world
            .sleeps
            .push_back(SleepAction::Resume(Duration::from_secs(10)));
        let (driver, world) = VirtualDriver::new(world);
        run_sign_in(driver).await;

        let world = world.borrow();
        let ticks = world
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Ticked {
                    day,
                    new_day,
                    resumed,
                } => Some((*day, *new_day, *resumed)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(ticks, vec![(1, false, false), (1, false, true)]);
        assert_eq!(
            world
                .events
                .iter()
                .filter(|event| matches!(event, Event::Attempt(_, _)))
                .count(),
            2
        );
    }

    #[tokio::test]
    async fn timeout_backoff_retries_after_one_and_two_seconds_then_uses_final_result() {
        let mut world = World::new(1);
        world.results = VecDeque::from([
            Err(Failure::Timeout),
            Err(Failure::Timeout),
            Err(Failure::Timeout),
        ]);
        let (driver, world) = VirtualDriver::new(world);
        run_sign_in(driver).await;

        let world = world.borrow();
        let attempts = world
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Attempt(day, time) => Some((*day, *time)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            attempts,
            vec![
                (1, Duration::ZERO),
                (1, Duration::from_secs(1)),
                (1, Duration::from_secs(3)),
            ]
        );
        let sleeps = world
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Slept(duration) => Some(*duration),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(sleeps, vec![Duration::from_secs(1), Duration::from_secs(2)]);
        assert_eq!(
            world.events.last(),
            Some(&Event::Applied(1, Err(Failure::Timeout)))
        );
    }

    #[tokio::test]
    async fn timeout_backoff_cancels_when_the_beijing_day_changes_during_delay() {
        let mut world = World::new(1);
        world.results = VecDeque::from([Err(Failure::Timeout)]);
        world.sleeps.push_back(SleepAction::SetDay(2));
        let (driver, world) = VirtualDriver::new(world);
        run_sign_in(driver).await;

        let world = world.borrow();
        assert_eq!(
            world
                .events
                .iter()
                .filter(|event| matches!(event, Event::Attempt(_, _)))
                .count(),
            1
        );
        assert_eq!(world.events.last(), Some(&Event::Cancelled(1)));
        assert!(world.events.contains(&Event::Slept(Duration::from_secs(1))));
        assert!(!world.events.contains(&Event::Slept(Duration::from_secs(2))));
    }

    #[tokio::test]
    async fn timeout_backoff_cancels_further_retries_when_retry_is_disabled() {
        let mut world = World::new(1);
        world.results = VecDeque::from([Err(Failure::Timeout)]);
        world.sleeps.push_back(SleepAction::DisableRetry);
        let (driver, world) = VirtualDriver::new(world);
        run_sign_in(driver).await;

        let world = world.borrow();
        assert_eq!(
            world
                .events
                .iter()
                .filter(|event| matches!(event, Event::Attempt(_, _)))
                .count(),
            1
        );
        assert_eq!(
            world.events.last(),
            Some(&Event::Applied(1, Err(Failure::Timeout)))
        );
    }

    #[tokio::test]
    async fn stale_result_is_discarded_after_the_clock_crosses_into_a_new_day() {
        let mut world = World::new(1);
        world.advance_day_on_attempt = true;
        let (driver, world) = VirtualDriver::new(world);
        run_sign_in(driver).await;

        let world = world.borrow();
        assert_eq!(
            world
                .events
                .iter()
                .filter(|event| matches!(event, Event::Applied(_, _)))
                .count(),
            0
        );
        assert_eq!(world.events.last(), Some(&Event::Cancelled(1)));
        assert_eq!(
            world
                .events
                .iter()
                .filter(|event| matches!(event, Event::Attempt(_, _)))
                .count(),
            1
        );
    }

    #[test]
    fn generation_invalidates_tokens_on_day_rollover_and_new_checks() {
        let initial = Clock {
            day: 10,
            suspended: Duration::ZERO,
        };
        let mut scheduler = SignInScheduler::new(initial);
        let first = scheduler.begin_check(10);
        assert!(scheduler.is_current(first));
        scheduler.tick(Clock {
            day: 11,
            suspended: Duration::ZERO,
        });
        assert!(!scheduler.is_current(first));

        let second = scheduler.begin_check(11);
        let third = scheduler.begin_check(11);
        assert!(!scheduler.is_current(second));
        assert!(scheduler.is_current(third));
        assert_eq!(
            scheduler.classify_result(
                third,
                Some(Clock {
                    day: 11,
                    suspended: Duration::ZERO,
                })
            ),
            ResultFreshness::Current
        );
        assert_eq!(
            scheduler.classify_result(
                third,
                Some(Clock {
                    day: 12,
                    suspended: Duration::ZERO,
                })
            ),
            ResultFreshness::DayChanged
        );
        assert!(!scheduler.is_current(third));
    }
}
