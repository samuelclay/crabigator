import type { Env } from './types/env';
import type { CloudPromptData, FlowEvent, SessionState } from './types/session';

/** Allow reconnects after a network change without keeping dead sessions live for hours. */
export const SESSION_DISCONNECT_GRACE_MS = 60_000;

export interface SessionLivePrompt {
    prompt: CloudPromptData | null;
    notificationPrompt: string | null;
    attentionPending: boolean;
}

export interface SessionPresenceResult {
    disconnected: Set<string>;
    flows: Map<string, FlowEvent>;
    prompts: Map<string, SessionLivePrompt>;
    states: Map<string, SessionState>;
}

/** D1 records the last reported state; only the session object knows if it is still live, its live prompt, and its flow scene. */
export async function sessionPresence(
    env: Env,
    sessions: { id: string; lastSeen: number }[],
): Promise<SessionPresenceResult> {
    const disconnected = new Set<string>();
    const flows = new Map<string, FlowEvent>();
    const prompts = new Map<string, SessionLivePrompt>();
    const states = new Map<string, SessionState>();
    await Promise.all(sessions.map(async ({ id, lastSeen }) => {
        try {
            const response = await env.SESSION.get(env.SESSION.idFromName(id)).fetch('https://internal/state');
            if (!response.ok) return;
            const state = await response.json() as {
                state?: SessionState;
                desktop_connected?: boolean;
                disconnected_at?: number | null;
                flow?: FlowEvent | null;
                attention_pending?: boolean;
                prompt?: CloudPromptData | null;
                notification_prompt?: string | null;
            };
            if (state.desktop_connected === false
                && Date.now() - (state.disconnected_at ?? lastSeen * 1000) >= SESSION_DISCONNECT_GRACE_MS) {
                disconnected.add(id);
                return;
            }
            if (state.state) {
                states.set(id, state.state);
            }
            if (state.flow && typeof state.flow.scene === 'string' && state.flow.scene.length > 0) {
                flows.set(id, state.flow);
            }
            if (state.attention_pending || state.prompt || state.notification_prompt) {
                prompts.set(id, {
                    prompt: state.prompt ?? null,
                    notificationPrompt: state.notification_prompt ?? null,
                    attentionPending: !!state.attention_pending,
                });
            }
        } catch {
            // An unavailable server is not evidence that the desktop stopped.
        }
    }));
    return { disconnected, flows, prompts, states };
}

/** D1 records the last reported state; only the session object knows if it is still live. */
export async function disconnectedSessions(
    env: Env,
    sessions: { id: string; lastSeen: number }[],
): Promise<Set<string>> {
    return (await sessionPresence(env, sessions)).disconnected;
}
