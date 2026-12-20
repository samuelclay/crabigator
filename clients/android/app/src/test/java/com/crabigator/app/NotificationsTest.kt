package com.crabigator.app

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class NotificationsTest {
    @Test fun resolvedCancellationMatchesAnsweredAndFallbackBannersOnly() {
        assertTrue(shouldCancelResolvedNotification(shownRevision = 4, resolvedRevision = 5))
        assertTrue(shouldCancelResolvedNotification(shownRevision = 5, resolvedRevision = 5))
        assertFalse(shouldCancelResolvedNotification(shownRevision = 6, resolvedRevision = 5))
        assertTrue(shouldCancelResolvedNotification(shownRevision = null, resolvedRevision = 5))
        assertTrue(shouldCancelResolvedNotification(shownRevision = -1, resolvedRevision = 5))
        assertFalse(shouldCancelResolvedNotification(shownRevision = 4, resolvedRevision = -1))
    }

    @Test fun streamEventsMapToNotificationActions() {
        assertEquals(
            NotificationStreamAction.ReconcileAll,
            notificationStreamAction(JSONObject("""{"type":"connected"}""")),
        )
        assertEquals(
            NotificationStreamAction.RemoveResolved("s-1", 12L),
            notificationStreamAction(JSONObject("""{"type":"attention_cleared","session":{"id":"s-1","resolved_revision":12}}""")),
        )
        assertEquals(
            NotificationStreamAction.Reconcile("s-1"),
            notificationStreamAction(JSONObject("""{"type":"attention_cleared","session":{"id":"s-1"}}""")),
        )
        assertEquals(
            NotificationStreamAction.Reconcile("s-1"),
            notificationStreamAction(JSONObject("""{"type":"prompt_updated","session":{"id":"s-1","prompt_revision":13}}""")),
        )
        assertEquals(
            NotificationStreamAction.Reconcile("s-1"),
            notificationStreamAction(JSONObject("""{"type":"question","session":{"id":"s-1"}}""")),
        )
        assertEquals(
            NotificationStreamAction.Remove("s-1"),
            notificationStreamAction(JSONObject("""{"type":"updated","session":{"id":"s-1","is_active":false}}""")),
        )
        assertEquals(
            NotificationStreamAction.Remove("s-1"),
            notificationStreamAction(JSONObject("""{"type":"updated","session":{"id":"s-1","ended_at":12345}}""")),
        )
        assertEquals(
            NotificationStreamAction.Reconcile("s-1"),
            notificationStreamAction(JSONObject("""{"type":"updated","session":{"id":"s-1","state":"thinking"}}""")),
        )
        assertEquals(
            NotificationStreamAction.Remove("s-1"),
            notificationStreamAction(JSONObject("""{"type":"deleted","session":{"id":"s-1"}}""")),
        )
        assertNull(
            notificationStreamAction(JSONObject("""{"type":"updated","session":{"id":"s-1","completions_changed_at":999}}""")),
        )
    }
}
