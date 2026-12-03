// Prompt panel, question tabs, inline inputs
export const promptCss = `
/* Prompt panel (questions, permissions) */
.prompt-panel {
    display: none;
    padding: 18px;
    background: linear-gradient(180deg, var(--bg-card) 0%, var(--bg-deep) 100%);
    border-bottom: 1px solid var(--border-dim);
}
.prompt-panel.visible { display: block; }
.prompt-header {
    font-family: 'JetBrains Mono', monospace;
    color: var(--accent-orange);
    font-size: 11px;
    font-weight: 600;
    margin-bottom: 10px;
    text-transform: none;
    letter-spacing: 0;
    display: flex;
    align-items: center;
    gap: 8px;
}
.prompt-header::before {
    content: '';
    width: 6px;
    height: 6px;
    background: var(--accent-orange);
    border-radius: 50%;
    box-shadow: 0 0 8px rgba(251, 146, 60, 0.5);
    animation: pulse-dot 2s ease-in-out infinite;
}
@keyframes pulse-dot {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.5; }
}
/* Question pager for multi-question prompts */
.question-nav {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex: 1;
    min-width: 0;
}
.question-nav-counter {
    color: var(--text-mid);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
}
.question-nav-btn {
    font-family: 'JetBrains Mono', monospace;
    font-size: 11px;
    font-weight: 600;
    color: var(--accent-cyan);
    background: rgba(34, 211, 238, 0.1);
    border: 1px solid rgba(34, 211, 238, 0.3);
    border-radius: 6px;
    padding: 4px 10px;
    cursor: pointer;
    transition: all 0.15s;
    white-space: nowrap;
}
.question-nav-btn:disabled {
    opacity: 0.35;
    cursor: default;
}
@media (hover: hover) and (pointer: fine) {
.question-nav-btn:not(:disabled):hover {
    background: rgba(34, 211, 238, 0.2);
    border-color: var(--accent-cyan);
}
}
.prompt-radio {
    display: inline-block;
    width: 14px;
    margin-right: 6px;
    color: var(--text-dim);
    font-size: 11px;
}
.prompt-option.selected .prompt-radio {
    color: var(--accent-cyan);
}
.prompt-other.selected input {
    border-color: var(--accent-cyan);
    background: rgba(34, 211, 238, 0.08);
}
.prompt-question {
    color: var(--text-bright);
    font-size: 14px;
    margin-bottom: 14px;
    line-height: 1.5;
    white-space: pre-wrap;
}
.prompt-options {
    display: flex;
    flex-direction: column;
    gap: 10px;
}
.prompt-option {
    font-family: 'JetBrains Mono', monospace;
    padding: 12px 14px;
    background: var(--bg-surface);
    border: 1px solid var(--border-dim);
    border-radius: 8px;
    cursor: pointer;
    transition: all 0.2s;
}
@media (hover: hover) and (pointer: fine) {
.prompt-option:hover {
    background: var(--bg-card);
    border-color: var(--accent-cyan);
    box-shadow: none;
}
}
.prompt-option.selected {
    border-color: var(--accent-cyan);
    background: rgba(34, 211, 238, 0.1);
    box-shadow: none;
}
.prompt-option-number {
    color: var(--text-dim);
    font-size: 11px;
    margin-right: 10px;
}
.prompt-option-label {
    color: var(--text-bright);
    font-weight: 500;
    font-size: 12px;
}
.prompt-option-desc {
    color: var(--text-mid);
    font-size: 11px;
    margin-top: 6px;
    padding-left: 24px;
}
.prompt-other {
    margin-top: 14px;
    display: flex;
    gap: 10px;
}
.prompt-other input {
    flex: 1;
    padding: 10px 14px;
    background: var(--bg-abyss);
    border: 1px solid var(--border-dim);
    border-radius: 8px;
    color: var(--text-bright);
    font-family: 'JetBrains Mono', monospace;
    font-size: 12px;
    transition: all 0.2s;
}
.prompt-other input:focus {
    outline: none;
    border-color: var(--accent-cyan);
    box-shadow: none;
}
.prompt-other button {
    font-family: 'JetBrains Mono', monospace;
    padding: 10px 18px;
    background: var(--accent-peach);
    border: none;
    border-radius: 8px;
    color: var(--bg-abyss);
    font-weight: 700;
    font-size: 11px;
    cursor: pointer;
    text-transform: none;
    letter-spacing: 0;
    transition: all 0.2s;
}
@media (hover: hover) and (pointer: fine) {
.prompt-other button:hover {
    transform: translateY(-1px);
    box-shadow: none;
}
}

/* Multi-select pages: each option is a checkbox */
.prompt-option.prompt-check {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
}
.prompt-checkbox {
    flex: 0 0 auto;
    width: 16px;
    height: 16px;
    margin-right: 10px;
    border: 1px solid var(--text-dim);
    border-radius: 4px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 11px;
    line-height: 1;
    color: var(--bg-abyss);
    transition: all 0.15s;
}
.prompt-check.checked {
    border-color: var(--accent-green);
    background: rgba(74, 222, 128, 0.08);
}
.prompt-check.checked .prompt-checkbox {
    background: var(--accent-green);
    border-color: var(--accent-green);
}
.prompt-check .prompt-option-desc {
    flex-basis: 100%;
    padding-left: 50px;
}
.prompt-submit-hint {
    font-family: 'JetBrains Mono', monospace;
    color: var(--text-dim);
    font-size: 11px;
}

/* "Review your answers" page */
.prompt-review {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 4px;
}
.prompt-review-item {
    font-family: 'JetBrains Mono', monospace;
    font-size: 12px;
    line-height: 1.5;
}
.prompt-review-q {
    color: var(--text-mid);
}
.prompt-review-a {
    color: var(--accent-green);
    padding-left: 16px;
    white-space: pre-wrap;
}
.prompt-review-ask {
    color: var(--text-bright);
    font-size: 13px;
    margin: 6px 0 2px;
}

/* Inline tab instruction inputs */
.prompt-option-row {
    display: flex;
    align-items: center;
    gap: 10px;
}
.prompt-option-row .prompt-option {
    flex: 1;
    min-width: 0;
}
.prompt-tab-wrapper {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: 0 0 auto;
}
.prompt-tab-input {
    font-family: 'JetBrains Mono', monospace;
    width: 180px;
    padding: 10px 12px;
    background: var(--bg-abyss);
    border: 1px solid var(--border-dim);
    border-radius: 8px;
    color: var(--text-bright);
    font-size: 11px;
    transition: all 0.2s;
}
.prompt-tab-input:focus {
    border-color: var(--accent-cyan);
    outline: none;
    box-shadow: none;
}
.prompt-tab-input::placeholder {
    color: var(--text-dim);
    font-size: 10px;
}
.prompt-tab-send {
    font-family: 'JetBrains Mono', monospace;
    padding: 8px 12px;
    background: var(--accent-peach);
    border: none;
    border-radius: 6px;
    color: var(--bg-abyss);
    font-weight: 700;
    font-size: 10px;
    cursor: pointer;
    text-transform: none;
    letter-spacing: 0;
    transition: all 0.2s;
    white-space: nowrap;
}
@media (hover: hover) and (pointer: fine) {
.prompt-tab-send:hover {
    transform: translateY(-1px);
    box-shadow: none;
}
}
@media (max-width: 768px) {
    .prompt-option-row {
        flex-direction: column;
        align-items: stretch;
    }
    .prompt-tab-wrapper {
        margin-top: 6px;
    }
    .prompt-tab-input {
        flex: 1;
        width: auto;
    }
}
`;
