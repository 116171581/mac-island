import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { isIslandMoving } from "../../lib/islandMotion";
import { getAgentStatus, type AgentStatusSnapshot } from "./api";
import { DEFAULT_AGENT_STATUS, listAgentStatuses } from "./status";

/**
 * Polls agent status and keeps the previous snapshot when nothing the island renders has changed.
 * With `enabled` false (the status light switched off) it stops polling and reports idle.
 */
export function useAgentStatus(enabled = true) {
  const [agentStatus, setAgentStatus] =
    useState<AgentStatusSnapshot>(DEFAULT_AGENT_STATUS);
  const isRefreshingAgentStatus = useRef(false);

  const refreshAgentStatus = useCallback(async () => {
    if (isRefreshingAgentStatus.current) {
      return;
    }

    isRefreshingAgentStatus.current = true;
    try {
      const snapshot = await getAgentStatus();
      setAgentStatus((currentState) => {
        const current = listAgentStatuses(currentState);
        const next = listAgentStatuses(snapshot);
        const unchanged =
          currentState.statusPath === snapshot.statusPath &&
          current.length === next.length &&
          next.every((entry, index) =>
            current[index].key === entry.key &&
            current[index].label === entry.label &&
            current[index].status.phase === entry.status.phase &&
            current[index].status.taskId === entry.status.taskId &&
            current[index].status.title === entry.status.title,
          );
        return unchanged ? currentState : snapshot;
      });
    } catch (error) {
      console.error("Failed to read agent status", error);
      setAgentStatus(DEFAULT_AGENT_STATUS);
    } finally {
      isRefreshingAgentStatus.current = false;
    }
  }, []);

  // A running task changes its phase while it works, and the light and the title follow it at
  // once; with nothing running the hooks write only on a state change, and one look a second is
  // plenty. The 5 Hz poll used to run whether or not anything was happening, which kept both the
  // process and the renderer awake for as long as the island was on screen.
  const active = useMemo(
    () =>
      listAgentStatuses(agentStatus).some(
        (entry) => entry.status.phase === "running" || entry.status.phase === "waiting",
      ),
    [agentStatus],
  );

  useEffect(() => {
    if (!enabled) {
      setAgentStatus(DEFAULT_AGENT_STATUS);
      return;
    }

    void refreshAgentStatus();

    const interval = window.setInterval(() => {
      // A change waits out the island's motion (islandMotion.ts): it re-renders the whole island.
      if (!isIslandMoving()) void refreshAgentStatus();
    }, active ? 200 : 1000);

    return () => window.clearInterval(interval);
  }, [enabled, active, refreshAgentStatus]);

  return agentStatus;
}
