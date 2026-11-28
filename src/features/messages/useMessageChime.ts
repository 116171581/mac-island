import { useEffect, useRef } from "react";
import { messageIdentity, type MessagePreview } from "./messagePreview";
import { playMessageChime } from "./messageChime";

/**
 * Chimes once for each new message the island previews. Every source applies its first snapshot
 * without previewing, so a preview here is always a message that arrived while the island ran.
 */
export function useMessageChime(preview: MessagePreview | null, enabled: boolean) {
  const chimedRef = useRef<string | null>(null);
  useEffect(() => {
    if (!preview) return;
    const identity = messageIdentity(preview);
    if (identity === chimedRef.current) return;
    chimedRef.current = identity;
    if (enabled) playMessageChime();
  }, [enabled, preview]);
}
