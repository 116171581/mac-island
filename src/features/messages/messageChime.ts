import chime from "../../assets/sounds/message.wav";

/**
 * The island's own chime for a new message (assets/sounds/message.wav, synthesized like the
 * agent pack). macOS only shows the banners another app already delivered, with whatever sound
 * that app's own settings give them, so the island plays one itself.
 */
const MESSAGE_CHIME_VOLUME = 0.75;
/** Two sources delivering in the same moment still chime once. */
const MESSAGE_CHIME_GAP_MS = 500;

let lastChimeAt = 0;

/** Plays the message chime, unless one has just played. */
export function playMessageChime() {
  const now = Date.now();
  if (now - lastChimeAt < MESSAGE_CHIME_GAP_MS) return;
  lastChimeAt = now;
  startChime();
}

/** Plays the chime once whatever the gap: the settings page's preview button. */
export function previewMessageChime() {
  startChime();
}

function startChime() {
  const audio = new Audio(chime);
  audio.volume = MESSAGE_CHIME_VOLUME;
  void audio.play().catch((reason: unknown) => console.error("Failed to play the message chime", reason));
}
