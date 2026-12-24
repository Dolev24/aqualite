// What of Dark Reader ends up in Aqualite. `shim.js` goes around it and stands in for the extension's `chrome`.
import './make';
import 'dr/inject/dynamic-theme/mv3-proxy';
import 'dr/inject/fallback';
import 'dr/inject/index'; // last, because it asks for the message as soon as it runs
