// Tracks asynchronous SAM 3D Body pose extraction jobs across screens via `fetchPoseExtraction`,
// polling while active and notifying completion or failure with automatic timer cleanup.
import { fetchPoseExtraction, type PoseExtraction } from "./api";

/** Polling interval while pose extraction jobs are in progress, in milliseconds. */
export const POSE_EXTRACT_POLL_MS = 2000;

export interface PoseExtractNotice {
  text: string;
  failed: boolean;
  poseId?: number | null;
  linkToPoses?: boolean;
}

class PoseExtractTracker {
  active = $state<PoseExtraction[]>([]);
  notice = $state<PoseExtractNotice | null>(null);
  /** Incremented whenever a tracked extraction completes so PosesScreen refreshes its list. */
  completedCount = $state(0);

  #timer: ReturnType<typeof setInterval> | null = null;
  #subscribers = 0;
  #polling = false;
  #linkHint = false;

  /** Registers an active UI listener; returns a cleanup callback for component unmount. */
  attach(): () => void {
    this.#subscribers += 1;
    this.#syncTimer();
    return () => {
      this.#subscribers = Math.max(0, this.#subscribers - 1);
      if (this.#subscribers === 0) {
        this.#clearTimer();
      }
    };
  }

  /** Begins tracking `job` until it reaches a terminal state (`done`, `failed`, `cancelled`). */
  track(job: PoseExtraction, options?: { linkToPoses?: boolean }): void {
    this.#linkHint = options?.linkToPoses === true;
    this.active = [job, ...this.active.filter((item) => item.id !== job.id)];
    this.notice = {
      text: `画像 #${job.source_picture} から 3D ポーズ抽出を開始しました（ジョブ #${job.id}）。完了するとポーズ一覧に追加されます。`,
      failed: false,
      linkToPoses: this.#linkHint,
    };
    this.#syncTimer();
  }

  /** Polls all currently active pose extraction jobs once. */
  async pollNow(): Promise<void> {
    if (this.#polling || this.active.length === 0) {
      return;
    }
    this.#polling = true;
    try {
      const snapshot = [...this.active];
      const remaining: PoseExtraction[] = [];
      let completedAny = false;
      for (const job of snapshot) {
        try {
          const latest = await fetchPoseExtraction(job.id);
          if (latest.state === "done") {
            completedAny = true;
            this.notice = {
              text: `3D ポーズ「${latest.name}」の抽出が完了しました。`,
              failed: false,
              poseId: latest.pose_id,
              linkToPoses: this.#linkHint,
            };
          } else if (latest.state === "failed") {
            this.notice = {
              text: `3D ポーズ抽出に失敗しました: ${latest.error ?? "不明なエラー"}`,
              failed: true,
            };
          } else if (latest.state === "cancelled") {
            this.notice = {
              text: `3D ポーズ抽出（ジョブ #${latest.id}）は中止されました。`,
              failed: false,
            };
          } else {
            remaining.push(latest);
          }
        } catch {
          // Keep job active so a transient network error retries on the next tick.
          remaining.push(job);
        }
      }
      // Preserve any newly tracked jobs added while awaiting fetchPoseExtraction.
      const seen = new Set(snapshot.map((j) => j.id));
      const addedDuringPoll = this.active.filter((j) => !seen.has(j.id));
      this.active = [...addedDuringPoll, ...remaining];
      if (completedAny) {
        this.completedCount += 1;
      }
    } finally {
      this.#polling = false;
      this.#syncTimer();
    }
  }

  dismiss(): void {
    this.notice = null;
  }

  /** Stops timers and clears tracked jobs and notices (for teardown and tests). */
  reset(): void {
    this.#clearTimer();
    this.active = [];
    this.notice = null;
    this.#polling = false;
    this.#linkHint = false;
  }

  #syncTimer(): void {
    if (this.active.length > 0 && this.#subscribers > 0) {
      if (this.#timer === null) {
        this.#timer = setInterval(() => {
          void this.pollNow();
        }, POSE_EXTRACT_POLL_MS);
      }
    } else {
      this.#clearTimer();
    }
  }

  #clearTimer(): void {
    if (this.#timer !== null) {
      clearInterval(this.#timer);
      this.#timer = null;
    }
  }
}

export const poseExtract = new PoseExtractTracker();
