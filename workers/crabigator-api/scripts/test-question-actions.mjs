import { runInNewContext } from 'node:vm';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { embedded, functions } from './dashboard-source.mjs';

for (const preview of [true, false]) {
    test(`${preview ? 'preview' : 'ordinary'} question sends exactly one answer`, async () => {
        const q = { options: [{ label: 'List', ...(preview ? { preview: 'List drawing' } : {}) }, { label: 'Cards' }] };
        const prompt = { questions: [q], cursor_row: 1 };
        let sent;
        const answer = runInNewContext(functions(embedded('prompt'), ['sendQuestionAnswer', 'leaveTextRowSteps']) + '\nsendQuestionAnswer', {
            sessionPromptData: new Map([['s', prompt]]), isScreenDriven: () => true, isGrokCard: () => false,
            postKeySequence: async (_id, steps) => { sent = JSON.parse(JSON.stringify(steps)); return true; },
            scrollToSession() {}, console,
        });
        await answer('s', 0, '2');
        assert.deepEqual(sent, [{ type: 'text', text: '2' }, ...(preview ? [{ type: 'key', key: 'enter' }] : [])]);
    });
}

function loadPromptHelpers(prompt, qIdx = 0) {
    let sent = null;
    const names = [
        'isScreenDriven', 'isGrokCard', 'hasReviewTab', 'questionPageAnswered',
        'canNavigateQuestion', 'leaveTextRowSteps', 'navigationSteps', 'navigateQuestion',
        'renderQuestionNav', 'renderQuestionOptions', 'sendReviewChoice', 'escapeHtml',
    ];
    const ctx = {
        sessionPromptData: new Map([['s', prompt]]),
        sessionQuestionIndex: new Map([['s', qIdx]]),
        currentQuestion: () => ({ prompt, q: prompt.questions?.[qIdx] || null }),
        postKeySequence: async (_id, steps) => { sent = JSON.parse(JSON.stringify(steps)); return true; },
        hidePromptPanel() {},
        forgetChecked() {},
        scrollToSession() {},
        console,
    };
    const api = runInNewContext(
        functions(embedded('prompt'), names) + `\n({ ${names.join(', ')} })`,
        ctx,
    );
    return { api, getSent: () => sent };
}

test('question navigation steps handle all five assistants and text rows', async () => {
    const q = { question: 'Crust?', options: [{ label: 'Thin', value: '1' }, { label: 'Thick', value: '2' }] };
    const qs = [q, q, q];

    // Claude on text row steps up before paging right
    {
        const { api, getSent } = loadPromptHelpers({ questions: qs, current_question: 0, cursor_row: 3 }, 0);
        await api.navigateQuestion('s', 1);
        assert.deepEqual(getSent(), [{ type: 'key', key: 'up' }, { type: 'key', key: 'right' }]);
    }
    // Claude review page pages left back to the last question
    {
        const { api, getSent } = loadPromptHelpers({ questions: qs, review: [{ question: 'Crust?', answer: 'Thick' }] }, 2);
        await api.navigateQuestion('s', -1);
        assert.deepEqual(getSent(), [{ type: 'key', key: 'left' }]);
    }
    // Antigravity write-in escapes before paging left
    {
        const { api, getSent } = loadPromptHelpers({ questions: qs, current_question: 1, ui: 'antigravity_write_in' }, 1);
        await api.navigateQuestion('s', -1);
        assert.deepEqual(getSent(), [{ type: 'key', key: 'escape' }, { type: 'key', key: 'left' }]);
    }
    // Codex confirm backs out with escape, and Proceed confirms with 1 + enter
    {
        const prompt = { questions: qs, review: [{ question: 'Crust?', answer: 'Thick' }], ui: 'codex_confirm' };
        const { api, getSent } = loadPromptHelpers(prompt, 2);
        await api.navigateQuestion('s', -1);
        assert.deepEqual(getSent(), [{ type: 'key', key: 'escape' }]);
        await api.sendReviewChoice('s', 1);
        assert.deepEqual(getSent(), [{ type: 'text', text: '1' }, { type: 'key', key: 'enter' }]);
    }
    // Codex async uses shift_right for back and shift_left for next
    {
        const { api, getSent } = loadPromptHelpers({ questions: qs, current_question: 1, ui: 'codex_async' }, 1);
        await api.navigateQuestion('s', -1);
        assert.deepEqual(getSent(), [{ type: 'key', key: 'shift_right' }]);
        await api.navigateQuestion('s', 1);
        assert.deepEqual(getSent(), [{ type: 'key', key: 'shift_left' }]);
    }
    // opencode Confirm submits with enter and cancels with escape
    {
        const { api, getSent } = loadPromptHelpers({ questions: qs, review: [], ui: 'opencode' }, 2);
        await api.sendReviewChoice('s', 1);
        assert.deepEqual(getSent(), [{ type: 'key', key: 'enter' }]);
        await api.sendReviewChoice('s', 2);
        assert.deepEqual(getSent(), [{ type: 'key', key: 'escape' }]);
    }
});

test('nav bar shows counter, Skip vs Next, Review boundary, and selected radio option', () => {
    const q = { question: 'Crust?', options: [{ label: 'Thin', value: '1' }, { label: 'Thick', value: '2' }] };
    const qs = [q, q, q];

    // Unanswered page 1 shows Skip and disables Back
    const unanswered = { questions: qs, current_question: 0, cursor_row: 1 };
    const { api: a1 } = loadPromptHelpers(unanswered, 0);
    const nav1 = a1.renderQuestionNav('s', unanswered, 0, false);
    assert.match(nav1, /1 of 3/);
    assert.match(nav1, /Skip →/);
    assert.equal(a1.canNavigateQuestion(unanswered, 0, false, -1), false);
    assert.equal(a1.canNavigateQuestion(unanswered, 0, false, 1), true);

    // Answered page 1 shows Next and highlights option 2 with filled dot
    const answered = { questions: qs, current_question: 0, checked: [2], cursor_row: 2 };
    const { api: a2 } = loadPromptHelpers(answered, 0);
    assert.match(a2.renderQuestionNav('s', answered, 0, false), /Next →/);
    const opts = a2.renderQuestionOptions('s', 0, q.options, answered);
    assert.match(opts, /prompt-option selected.*●.*Thick/s);
    assert.match(opts, /○.*Thin/s);

    // Last page: Claude/opencode allow advancing to Review, while Grok/Codex/Antigravity disable Next
    const lastClaude = { questions: qs, current_question: 2, cursor_row: 1 };
    const { api: a3 } = loadPromptHelpers(lastClaude, 2);
    assert.equal(a3.canNavigateQuestion(lastClaude, 2, false, 1), true);
    assert.match(a3.renderQuestionNav('s', lastClaude, 2, false), /Review →/);

    for (const ui of ['grok_card', 'codex_sync', 'antigravity']) {
        const last = { questions: qs, current_question: 2, cursor_row: 1, ui };
        const { api } = loadPromptHelpers(last, 2);
        assert.equal(api.canNavigateQuestion(last, 2, false, 1), false, `${ui} has no review tab`);
    }
});
