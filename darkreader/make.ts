// The parts of Dark Reader's background page that write the message for a page. `dark.rs` has chosen the theme and looked up
// the fixes for the website.
import createCSSFilterStylesheet from 'dr/generators/css-filter';
import {getDetectorHintsFor} from 'dr/generators/detector-hints';
import {getDynamicThemeFixesFor} from 'dr/generators/dynamic-theme';
import createStaticStylesheet from 'dr/generators/static-theme';
import {createSVGFilterStylesheet, getSVGFilterMatrixValue, getSVGReverseFilterMatrixValue} from 'dr/generators/svg-filter';
import {ThemeEngine} from 'dr/generators/theme-engines';
import {indexSitesFixesConfig} from 'dr/generators/utils/parse';
import {MessageTypeBGtoCS as Type} from 'dr/utils/message';

declare const chrome: any;

/** As `getTabMessage` in Dark Reader's background/extension.ts. `a` is the answer of `dark.rs`. */
chrome.make = (a: any, url: string, top: boolean) => {
    if (!a.theme) {
        return {type: Type.CLEAN_UP};
    }
    const {theme, fixes} = a;
    const index = indexSitesFixesConfig(fixes);
    const detectorHints = a.hints == null ? null : getDetectorHintsFor(url, a.hints, indexSitesFixesConfig(a.hints));
    const detectDarkTheme = a.detect && (top || Boolean(detectorHints?.some((h) => h.iframe)));
    const data: any = {theme, detectDarkTheme, detectorHints};
    switch (theme.engine) {
        case ThemeEngine.cssFilter:
            return {type: Type.ADD_CSS_FILTER, data: {...data, css: createCSSFilterStylesheet(theme, url, top, fixes, index)}};
        case ThemeEngine.svgFilter:
            return {type: Type.ADD_SVG_FILTER, data: {
                ...data,
                css: createSVGFilterStylesheet(theme, url, top, fixes, index),
                svgMatrix: getSVGFilterMatrixValue(theme),
                svgReverseMatrix: getSVGReverseFilterMatrixValue(),
            }};
        case ThemeEngine.staticTheme:
            return {type: Type.ADD_STATIC_THEME, data: {...data, css: createStaticStylesheet(theme, url, top, fixes, index)}};
        default:
            return {type: Type.ADD_DYNAMIC_THEME, data: {...data, fixes: getDynamicThemeFixesFor(url, fixes, index, a.pdf), isIFrame: !top}};
    }
};
