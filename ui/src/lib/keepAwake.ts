// Keeping a phone's screen on while a page shows, e.g. the chaos button:
// the browser's Screen Wake Lock where it offers one (only on HTTPS or
// localhost), taken again whenever the page shows again, as the browser
// lets it go when the page is hidden; else, or when the browser refuses
// it, a silent video looping out of sight, for which browsers keep the
// screen on as well.

/** What `keepAwake` needs of the browser. */
export interface AwakeEnv {
  /** The Screen Wake Lock API; `null` where there is none. */
  wakeLock: { request(type: 'screen'): Promise<{ release(): Promise<void> }> } | null;
  /** Whether the page is shown now. */
  visible(): boolean;
  /** Calls `listener` whenever the page is shown or hidden; gives a way
   * to stop. */
  onVisibility(listener: () => void): () => void;
  /** Starts the silent video; gives a way to stop it. */
  playVideo(): () => void;
}

/** Keeps the screen on until the function it gives is called. */
export function keepAwake(env: AwakeEnv): () => void {
  let stopped = false;
  let lock: { release(): Promise<void> } | null = null;
  let stopVideo: (() => void) | null = null;
  let stopListening: (() => void) | null = null;

  const fallBack = () => {
    stopListening?.();
    stopListening = null;
    if (!stopped && stopVideo === null) stopVideo = env.playVideo();
  };

  const take = () => {
    const wakeLock = env.wakeLock;
    if (stopped || lock !== null || wakeLock === null || !env.visible()) return;
    wakeLock.request('screen').then((taken) => {
      if (stopped) void taken.release().catch(() => {});
      else lock = taken;
    }, fallBack);
  };

  if (env.wakeLock === null) {
    fallBack();
  } else {
    stopListening = env.onVisibility(() => {
      // The browser let the lock go while the page was hidden.
      if (!env.visible()) lock = null;
      else take();
    });
    take();
  }

  return () => {
    stopped = true;
    stopListening?.();
    stopVideo?.();
    void lock?.release().catch(() => {});
    lock = null;
  };
}

/** The browser as `keepAwake` needs it. */
export function browserAwakeEnv(): AwakeEnv {
  const wakeLock =
    window.isSecureContext && 'wakeLock' in navigator
      ? (navigator.wakeLock as AwakeEnv['wakeLock'])
      : null;
  return {
    wakeLock,
    visible: () => document.visibilityState === 'visible',
    onVisibility(listener) {
      document.addEventListener('visibilitychange', listener);
      return () => document.removeEventListener('visibilitychange', listener);
    },
    playVideo() {
      const video = document.createElement('video');
      video.muted = true;
      video.loop = true;
      video.playsInline = true;
      video.setAttribute('playsinline', '');
      video.setAttribute('aria-hidden', 'true');
      Object.assign(video.style, {
        position: 'fixed',
        width: '1px',
        height: '1px',
        opacity: '0',
        pointerEvents: 'none',
      });
      for (const [src, type] of [
        ['/keep-awake.webm', 'video/webm'],
        ['/keep-awake.mp4', 'video/mp4'],
      ]) {
        const source = document.createElement('source');
        source.src = src;
        source.type = type;
        video.append(source);
      }
      document.body.append(video);
      // Browsers may play only after a touch: try again with each one.
      const play = () => void video.play().catch(() => {});
      play();
      document.addEventListener('pointerdown', play);
      return () => {
        document.removeEventListener('pointerdown', play);
        video.pause();
        video.remove();
      };
    },
  };
}
