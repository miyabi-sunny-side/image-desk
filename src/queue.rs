//! The queue of the desk as decisions, apart from what carries them out: which job is drawn
//! next, how a job that is drawn goes on from what `ComfyUI` answers (after a restart too),
//! and whether `ComfyUI` lets go of its models before the next one. `ComfyUI` is given one job
//! at a time.
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::comfyui::{Picture, Progress, Unsent};

/// What a job draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A candidate of a gacha: a quick draft.
    Draft,
    /// The finished picture of a chosen candidate.
    Final,
}

/// Where a job stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Waiting,
    /// Being drawn: given to `ComfyUI`, or about to be.
    Running,
    Done,
    Failed,
    Cancelled,
}

impl State {
    /// Whether the job is still to be drawn.
    #[must_use]
    pub const fn open(self) -> bool {
        matches!(self, Self::Waiting | Self::Running)
    }
}

/// A job that is still to be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Open {
    pub id: i64,
    pub kind: Kind,
    pub state: State,
}

/// The job to draw next of `open`: the one being drawn, which a restart left so; then the
/// finished pictures asked for, before the drafts that wait; each in the order asked. While
/// the queue is `held`, the one being drawn alone.
#[must_use]
pub fn next(open: &[Open], held: bool) -> Option<i64> {
    let rank = |job: &Open| match (job.state, job.kind) {
        (State::Running, _) => 0,
        (_, Kind::Final) => 1,
        (_, Kind::Draft) => 2,
    };
    open.iter()
        .filter(|job| job.state.open() && (!held || job.state == State::Running))
        .min_by_key(|job| (rank(job), job.id))
        .map(|job| job.id)
}

/// Whether `ComfyUI` is to let go of the models it holds before a job of `next` is drawn,
/// when the last job given to it was of `last`: when the family (or the tool) changes, and
/// only where the desk manages the models (`manage`), not where a router in front of `ComfyUI`
/// does.
#[must_use]
pub fn free_before<T: PartialEq + Copy>(manage: bool, last: Option<T>, next: T) -> bool {
    manage && last.is_some_and(|last| last != next)
}

/// The bits of the prompt id of job `id` of the database of `instance`: one job is one
/// prompt, found again by it after a restart, and the jobs of two databases never share one.
#[must_use]
pub fn prompt_bits(instance: u64, id: i64) -> u128 {
    // the ids of jobs are positive, far below the two bits of the UUID's variant
    (u128::from(instance) << 64) | u128::from(id.cast_unsigned())
}

/// What the drawing of a job does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Give the graph to `ComfyUI`.
    Submit,
    /// Ask `ComfyUI` where the prompt stands.
    Look,
    /// Fetch the picture it showed.
    Fetch(Picture),
    /// The job failed, for this reason.
    Fail(String),
    /// `ComfyUI` cannot be reached, for this reason: wait a while and [`Run::resume`].
    Unavailable(String),
}

/// What an auxiliary graph execution (pose extraction, turnaround, 3D mesh/rig) does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuxStep {
    /// Give the graph to `ComfyUI`.
    Submit,
    /// Ask `ComfyUI` where the prompt stands.
    Look,
    /// Read outputs from history, with any preview pictures `ComfyUI` showed.
    Finish(Vec<Picture>),
    /// The auxiliary job failed, for this reason.
    Fail(String),
    /// `ComfyUI` cannot be reached, for this reason: wait a while and [`Run::resume_aux`].
    Unavailable(String),
}

/// How many times a prompt `ComfyUI` took is given again when it no longer knows of it,
/// before the job fails.
pub const LOST_MOST: u32 = 3;

/// Whether `ComfyUI` has the prompt of a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Queued {
    No,
    /// It may: it was given before a restart, or the answer did not come.
    Maybe,
    Yes,
}

/// The drawing of one job, as `ComfyUI` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    queued: Queued,
    /// How many times `ComfyUI` lost the prompt it had taken.
    lost: u32,
}

impl Run {
    /// A job that waited: `ComfyUI` has nothing of it.
    #[must_use]
    pub const fn fresh() -> Self {
        Self {
            queued: Queued::No,
            lost: 0,
        }
    }

    /// A job that was being drawn when the desk stopped: `ComfyUI` may have it, made or not.
    #[must_use]
    pub const fn resumed() -> Self {
        Self {
            queued: Queued::Maybe,
            lost: 0,
        }
    }

    /// What to do first, and again once `ComfyUI` can be reached after it could not.
    #[must_use]
    pub fn resume(&self) -> Step {
        match self.queued {
            Queued::No => Step::Submit,
            Queued::Maybe | Queued::Yes => Step::Look,
        }
    }

    /// What to do after the graph was given to `ComfyUI`, by its answer.
    pub fn sent(&mut self, answer: Result<String, Unsent>) -> Step {
        match answer {
            Ok(_) => {
                self.queued = Queued::Yes;
                Step::Look
            }
            Err(Unsent::Refused(why)) => {
                self.queued = Queued::No;
                Step::Fail(why)
            }
            Err(Unsent::Unanswered(why)) => {
                self.queued = Queued::Maybe;
                Step::Unavailable(why)
            }
        }
    }

    /// What to do after `ComfyUI` was asked where the prompt stands, by its answer.
    pub fn looked(&mut self, answer: Result<Progress, String>) -> Step {
        let progress = match answer {
            Ok(progress) => progress,
            Err(why) => return Step::Unavailable(why),
        };
        match progress {
            Progress::Working => {
                self.queued = Queued::Yes;
                Step::Look
            }
            Progress::Done(pictures) => pictures.into_iter().next().map_or_else(
                || Step::Fail("ComfyUI made the prompt and showed no picture".into()),
                Step::Fetch,
            ),
            Progress::Failed(why) => Step::Fail(why),
            Progress::Unknown => {
                if self.queued == Queued::Yes {
                    self.lost += 1;
                    if self.lost > LOST_MOST {
                        return Step::Fail(format!(
                            "ComfyUI lost the prompt {} times after it took it",
                            self.lost
                        ));
                    }
                }
                self.queued = Queued::No;
                Step::Submit
            }
        }
    }

    /// What to do when `ComfyUI` made the prompt and no longer has the picture it showed: it
    /// lost it as it would lose the prompt.
    pub fn gone(&mut self) -> Step {
        self.queued = Queued::Yes;
        self.looked(Ok(Progress::Unknown))
    }

    /// Whether `ComfyUI` is to be told to stop the prompt when the job is cancelled: it may
    /// have it.
    #[must_use]
    pub fn stops(&self) -> bool {
        self.queued != Queued::No
    }

    /// What an auxiliary job does first, and again once `ComfyUI` can be reached.
    #[must_use]
    pub fn resume_aux(&self) -> AuxStep {
        match self.queued {
            Queued::No => AuxStep::Submit,
            Queued::Maybe | Queued::Yes => AuxStep::Look,
        }
    }

    /// What an auxiliary job does after its graph was given to `ComfyUI`, by its answer.
    pub fn sent_aux(&mut self, answer: Result<String, Unsent>) -> AuxStep {
        match self.sent(answer) {
            Step::Submit => AuxStep::Submit,
            Step::Look => AuxStep::Look,
            Step::Fetch(pic) => AuxStep::Finish(vec![pic]),
            Step::Fail(why) => AuxStep::Fail(why),
            Step::Unavailable(why) => AuxStep::Unavailable(why),
        }
    }

    /// What an auxiliary job does after `ComfyUI` was asked where its prompt stands. Unlike
    /// [`Self::looked`], `Progress::Done` with zero preview images still succeeds because
    /// auxiliary graphs may emit only file or text outputs.
    pub fn looked_aux(&mut self, answer: Result<Progress, String>) -> AuxStep {
        let progress = match answer {
            Ok(progress) => progress,
            Err(why) => return AuxStep::Unavailable(why),
        };
        match progress {
            Progress::Working => {
                self.queued = Queued::Yes;
                AuxStep::Look
            }
            Progress::Done(pictures) => AuxStep::Finish(pictures),
            Progress::Failed(why) => AuxStep::Fail(why),
            Progress::Unknown => {
                if self.queued == Queued::Yes {
                    self.lost += 1;
                    if self.lost > LOST_MOST {
                        return AuxStep::Fail(format!(
                            "ComfyUI lost the prompt {} times after it took it",
                            self.lost
                        ));
                    }
                }
                self.queued = Queued::No;
                AuxStep::Submit
            }
        }
    }

    /// What an auxiliary job does when `ComfyUI` reported completion but the history entry is
    /// already gone before outputs could be read.
    pub fn gone_aux(&mut self) -> AuxStep {
        self.queued = Queued::Yes;
        self.looked_aux(Ok(Progress::Unknown))
    }
}

/// How long to wait before trying again after `ComfyUI` could not be reached `times` times in
/// a row: twice as long each time, from a second, up to half a minute.
#[must_use]
pub fn backoff(times: u32) -> Duration {
    let doubled = 1_u64 << times.saturating_sub(1).min(5);
    Duration::from_secs(doubled.min(30))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(id: i64, kind: Kind, state: State) -> Open {
        Open { id, kind, state }
    }

    #[test]
    fn while_the_queue_is_held_only_the_job_under_way_is_drawn() {
        let waiting = [
            open(3, Kind::Draft, State::Waiting),
            open(9, Kind::Final, State::Waiting),
        ];
        assert_eq!(next(&waiting, true), None, "none is begun");
        assert_eq!(next(&waiting, false), Some(9));
        // the one a restart left being drawn is drawn to its end
        let under_way = [
            open(3, Kind::Draft, State::Waiting),
            open(4, Kind::Draft, State::Running),
        ];
        assert_eq!(next(&under_way, true), Some(4));
    }

    #[test]
    fn the_drafts_are_drawn_in_the_order_they_were_asked_for() {
        let jobs = [
            open(5, Kind::Draft, State::Waiting),
            open(3, Kind::Draft, State::Waiting),
            open(4, Kind::Draft, State::Waiting),
        ];
        assert_eq!(next(&jobs, false), Some(3));
        assert_eq!(next(&[], false), None, "nothing to draw");
    }

    #[test]
    fn a_finished_picture_is_drawn_before_the_drafts_that_wait_but_does_not_stop_the_one_drawn() {
        let jobs = [
            open(3, Kind::Draft, State::Waiting),
            open(9, Kind::Final, State::Waiting),
            open(8, Kind::Final, State::Waiting),
        ];
        assert_eq!(next(&jobs, false), Some(8));
        let jobs = [
            open(2, Kind::Draft, State::Running),
            open(3, Kind::Draft, State::Waiting),
            open(8, Kind::Final, State::Waiting),
        ];
        assert_eq!(next(&jobs, false), Some(2), "the one being drawn goes on");
    }

    #[test]
    fn the_job_a_restart_left_being_drawn_is_taken_up_again_first() {
        let jobs = [
            open(8, Kind::Final, State::Waiting),
            open(4, Kind::Draft, State::Running),
        ];
        assert_eq!(next(&jobs, false), Some(4));
        let jobs = [
            open(2, Kind::Draft, State::Waiting),
            open(8, Kind::Final, State::Running),
        ];
        assert_eq!(next(&jobs, false), Some(8));
    }

    #[test]
    fn jobs_that_are_no_longer_open_are_not_drawn() {
        for state in [State::Done, State::Failed, State::Cancelled] {
            let jobs = [open(1, Kind::Final, state), open(2, Kind::Draft, state)];
            assert_eq!(next(&jobs, false), None, "{state:?}");
            assert!(!state.open(), "{state:?}");
        }
        assert!(State::Waiting.open() && State::Running.open());
    }

    #[test]
    fn comfyui_lets_go_of_its_models_when_the_family_changes_and_the_desk_manages_them() {
        use crate::orders::Holds;
        use image_desk_catalog::Family::{Anima, MossImage, Sdxl};
        use image_desk_catalog::Operation::{Cutout, Upscale};
        assert!(free_before(true, Some(Anima), MossImage));
        assert!(free_before(true, Some(MossImage), Sdxl));
        assert!(!free_before(true, Some(Anima), Anima), "the same family");
        // nothing is known to be held: the first job since the database was made
        assert!(!free_before(true, None, Anima));
        // a router in front of ComfyUI lets go of them itself
        assert!(!free_before(false, Some(Anima), MossImage));
        // a tool is held as a family is
        assert!(free_before(
            true,
            Some(Holds::Family(Anima)),
            Holds::Tool(Upscale)
        ));
        assert!(free_before(
            true,
            Some(Holds::Tool(Upscale)),
            Holds::Tool(Cutout)
        ));
        assert!(!free_before(
            true,
            Some(Holds::Tool(Cutout)),
            Holds::Tool(Cutout)
        ));
    }

    #[test]
    fn the_prompt_of_a_job_is_its_own_and_the_same_each_time() {
        let id = |instance, job| crate::comfyui::prompt_id(prompt_bits(instance, job));
        assert_eq!(id(0x0123_4567_89ab_cdef, 42), id(0x0123_4567_89ab_cdef, 42));
        assert_ne!(id(7, 41), id(7, 42), "another job");
        assert_ne!(id(7, 42), id(8, 42), "another database");
        assert_ne!(id(u64::MAX, 1), id(u64::MAX, 2));
        assert_ne!(id(1, i64::from(u32::MAX) + 1), id(1, 1), "a job of many");
    }

    fn picture(name: &str) -> Picture {
        Picture {
            filename: name.into(),
            subfolder: String::new(),
            kind: "temp".into(),
        }
    }

    #[test]
    fn a_job_that_waited_is_given_to_comfyui_and_its_picture_fetched_once_made() {
        let mut run = Run::fresh();
        assert_eq!(run.resume(), Step::Submit);
        assert_eq!(run.sent(Ok("p".into())), Step::Look);
        assert_eq!(run.looked(Ok(Progress::Working)), Step::Look);
        assert_eq!(
            run.looked(Ok(Progress::Done(vec![picture("a.png"), picture("b.png")]))),
            Step::Fetch(picture("a.png"))
        );
    }

    #[test]
    fn a_job_fails_with_what_comfyui_said_when_it_refused_or_failed_it() {
        let mut run = Run::fresh();
        assert_eq!(
            run.sent(Err(Unsent::Refused("no such model".into()))),
            Step::Fail("no such model".into())
        );
        let mut run = Run::fresh();
        run.sent(Ok("p".into()));
        assert_eq!(
            run.looked(Ok(Progress::Failed("CUDA out of memory".into()))),
            Step::Fail("CUDA out of memory".into())
        );
        let mut run = Run::fresh();
        run.sent(Ok("p".into()));
        assert!(
            matches!(run.looked(Ok(Progress::Done(Vec::new()))), Step::Fail(_)),
            "made, and showed nothing"
        );
    }

    #[test]
    fn a_job_left_being_drawn_is_looked_for_first_and_given_again_only_when_comfyui_has_none_of_it()
    {
        // made while the desk was down: its picture is taken up
        let mut run = Run::resumed();
        assert_eq!(run.resume(), Step::Look);
        assert_eq!(
            run.looked(Ok(Progress::Done(vec![picture("a.png")]))),
            Step::Fetch(picture("a.png"))
        );
        // still being made: waited for
        let mut run = Run::resumed();
        assert_eq!(run.looked(Ok(Progress::Working)), Step::Look);
        // never given, or ComfyUI started again since
        let mut run = Run::resumed();
        assert_eq!(run.looked(Ok(Progress::Unknown)), Step::Submit);
        assert_eq!(run.sent(Ok("p".into())), Step::Look);
    }

    #[test]
    fn a_prompt_comfyui_took_and_lost_is_given_again_a_few_times() {
        let mut run = Run::fresh();
        for _ in 0..LOST_MOST {
            assert_eq!(run.sent(Ok("p".into())), Step::Look);
            assert_eq!(run.looked(Ok(Progress::Unknown)), Step::Submit);
        }
        assert_eq!(run.sent(Ok("p".into())), Step::Look);
        assert!(matches!(
            run.looked(Ok(Progress::Unknown)),
            Step::Fail(why) if why.contains("lost")
        ));
    }

    #[test]
    fn a_picture_comfyui_made_and_no_longer_has_is_drawn_again_a_few_times() {
        let shown = || Ok(Progress::Done(vec![picture("a.png")]));
        for mut run in [Run::fresh(), Run::resumed()] {
            for _ in 0..LOST_MOST {
                run.sent(Ok("p".into()));
                assert_eq!(run.looked(shown()), Step::Fetch(picture("a.png")));
                assert_eq!(run.gone(), Step::Submit);
            }
            run.sent(Ok("p".into()));
            run.looked(shown());
            assert!(matches!(run.gone(), Step::Fail(why) if why.contains("lost")));
        }
    }

    #[test]
    fn while_comfyui_cannot_be_reached_the_job_waits_and_looks_for_a_prompt_it_may_have_taken() {
        // the graph may have reached it: it is looked for before it is given again
        let mut run = Run::fresh();
        assert_eq!(
            run.sent(Err(Unsent::Unanswered("timed out".into()))),
            Step::Unavailable("timed out".into())
        );
        assert_eq!(run.resume(), Step::Look);
        assert_eq!(run.looked(Ok(Progress::Unknown)), Step::Submit);
        // an answer that did not come while the prompt is made changes nothing
        let mut run = Run::fresh();
        run.sent(Ok("p".into()));
        assert_eq!(
            run.looked(Err("connection refused".into())),
            Step::Unavailable("connection refused".into())
        );
        assert_eq!(run.resume(), Step::Look);
        assert_eq!(run.looked(Ok(Progress::Working)), Step::Look);
        // before anything was given, it is given once it can be
        let run = Run::fresh();
        assert_eq!(run.resume(), Step::Submit);
    }

    #[test]
    fn a_cancelled_job_is_stopped_in_comfyui_when_comfyui_may_have_it() {
        let mut run = Run::fresh();
        assert!(!run.stops(), "nothing given yet");
        run.sent(Err(Unsent::Unanswered("timed out".into())));
        assert!(run.stops(), "it may have reached ComfyUI");
        let mut run = Run::fresh();
        run.sent(Ok("p".into()));
        assert!(run.stops());
        assert!(Run::resumed().stops(), "given before the restart");
        let mut run = Run::resumed();
        run.looked(Ok(Progress::Unknown));
        assert!(!run.stops(), "ComfyUI has none of it");
    }

    #[test]
    fn the_wait_for_comfyui_doubles_up_to_half_a_minute() {
        let waits: Vec<u64> = (1..=8).map(|times| backoff(times).as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 30, 30, 30]);
        assert_eq!(backoff(0), Duration::from_secs(1));
        assert_eq!(backoff(u32::MAX), Duration::from_secs(30));
    }

    #[test]
    fn aux_run_resubmits_on_unknown_up_to_limit_and_allows_empty_done_images() {
        let mut run = Run::fresh();
        assert_eq!(run.resume_aux(), AuxStep::Submit);
        for _ in 0..LOST_MOST {
            assert_eq!(run.sent_aux(Ok("p".into())), AuxStep::Look);
            assert_eq!(run.looked_aux(Ok(Progress::Unknown)), AuxStep::Submit);
        }
        assert_eq!(run.sent_aux(Ok("p".into())), AuxStep::Look);
        assert!(matches!(
            run.looked_aux(Ok(Progress::Unknown)),
            AuxStep::Fail(why) if why.contains("lost")
        ));

        // Empty image outputs still finish for non-image auxiliary graphs.
        let mut run = Run::fresh();
        assert_eq!(run.sent_aux(Ok("p".into())), AuxStep::Look);
        assert_eq!(
            run.looked_aux(Ok(Progress::Done(vec![]))),
            AuxStep::Finish(vec![])
        );

        // Transient failure during submit resyncs via Look before re-submitting.
        let mut run = Run::fresh();
        assert_eq!(
            run.sent_aux(Err(Unsent::Unanswered("503".into()))),
            AuxStep::Unavailable("503".into())
        );
        assert_eq!(run.resume_aux(), AuxStep::Look);
        assert_eq!(run.looked_aux(Ok(Progress::Unknown)), AuxStep::Submit);
    }
}
