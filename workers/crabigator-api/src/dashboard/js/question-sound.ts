export const questionSoundJs = `
        let questionAudio;
        const activeQuestionNotifications = new Map();
        function questionSoundEnabled() {
            return localStorage.getItem('questionSound') !== 'off';
        }

        // Browsers can only start audio after a click, tap or key press.
        function unlockQuestionAudio() {
            if (!questionSoundEnabled()) return;
            const Audio = window.AudioContext || window.webkitAudioContext;
            if (!Audio) return;
            questionAudio ??= new Audio();
            if (questionAudio.state === 'suspended') questionAudio.resume().catch(() => {});
        }

        function setQuestionSound(enabled) {
            localStorage.setItem('questionSound', enabled ? 'on' : 'off');
            if (enabled) unlockQuestionAudio();
        }

        function dismissQuestionNotification(sessionId) {
            const existing = activeQuestionNotifications.get(sessionId);
            if (!existing) return;
            activeQuestionNotifications.delete(sessionId);
            try { existing.close(); } catch {}
        }

        function playQuestionSound(session) {
            if ((singleSessionId && !sessionMatchesFocus(session)) || !questionSoundEnabled()) return;
            // Use the system notification sound when the browser can deliver it.
            if (window.Notification?.permission === 'granted') {
                try {
                    dismissQuestionNotification(session.id);
                    const note = new Notification('Crabigator', { body: 'A session has a question.', tag: 'question-' + session.id, renotify: true });
                    activeQuestionNotifications.set(session.id, note);
                    note.onclose = () => {
                        if (activeQuestionNotifications.get(session.id) === note) activeQuestionNotifications.delete(session.id);
                    };
                    return;
                } catch { /* Some mobile browsers only support service worker notifications. */ }
            }
            if (questionAudio?.state !== 'running') return;
            const tone = questionAudio.createOscillator();
            const volume = questionAudio.createGain();
            tone.connect(volume).connect(questionAudio.destination);
            const now = questionAudio.currentTime;
            tone.frequency.value = 800;
            volume.gain.setValueAtTime(0.001, now);
            volume.gain.exponentialRampToValueAtTime(0.13, now + 0.01);
            volume.gain.exponentialRampToValueAtTime(0.001, now + 0.18);
            tone.start(now);
            tone.stop(now + 0.19);
        }
`;
