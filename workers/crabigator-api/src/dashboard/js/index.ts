import { conductorJs } from './conductor';
// Dashboard JavaScript - combined export
import { constantsJs } from './constants';
import { viewPrefsJs } from './view-prefs';
import { sessionRowJs } from './session-row';
import { viewPanelJs } from './view-panel';
import { scrollbackJs } from './scrollback';
import { terminalJs } from './terminal';
import { styleJs } from './style';
import { sessionsPopoverJs } from './sessions-popover';
import { sidebarJs } from './sidebar';
import { deployJs } from './deploy';
import { inputJs } from './input';
import { keyboardJs } from './keyboard';
import { layoutJs } from './layout';
import { ansiJs } from './ansi';
import { utilsJs } from './utils';
import { questionSoundJs } from './question-sound';
import { sessionJs } from './session';
import { sessionStateJs } from './session-state';
import { formatJs } from './format';
import { statsWidgetJs } from './stats-widget';
import { gitWidgetJs } from './git-widget';
import { changesWidgetJs } from './changes-widget';
import { eventsJs } from './events';
import { promptJs } from './prompt';
import { voiceJs } from './voice';
import { sseJs } from './sse';
import { viewerActivityJs } from './viewer-activity';
import { pairingJs } from './pairing';
import { subscriptionJs } from './subscription';
import { prBoardJs } from './pr-board';
import { toplineJs } from './topline';
import { sessionMarkJs } from './session-mark';
import { modulePanelJs } from './module-panel';
import { modulesJs } from './modules';
import { flowJs } from './flow';
import { initJs } from './init';

export const dashboardJs = [
    constantsJs,
    viewPrefsJs,  // Must be after constantsJs (reads the old "Visible stats" choices)
    sessionRowJs,
    sessionMarkJs,
    terminalJs,
    scrollbackJs,
    styleJs,
    sessionsPopoverJs,
    sidebarJs,
    deployJs,
    inputJs,
    keyboardJs,
    layoutJs,
    ansiJs,
    utilsJs,
    questionSoundJs,
    sessionJs,
    sessionStateJs,
    formatJs,
    statsWidgetJs,
    gitWidgetJs,
    changesWidgetJs,
    viewerActivityJs,  // Must be before eventsJs (defines sendViewerHeartbeat)
    eventsJs,
    promptJs,
    voiceJs,
    sseJs,
    pairingJs,
    subscriptionJs,  // Must be after pairingJs (uses getAuthHeaders)
    prBoardJs,  // Must be after pairingJs and changesWidgetJs (uses getAuthHeaders, PR helpers)
    toplineJs,  // Must be after prBoardJs and flow helpers
    viewPanelJs,  // Must be before modulesJs: its Escape handling runs ahead of the fullscreen session's
    modulePanelJs,
    modulesJs,
    flowJs,
    conductorJs,
    initJs
].join('\n');
