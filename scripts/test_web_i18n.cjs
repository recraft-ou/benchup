const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const catalog = require('../assets/i18n/en_US.json');
const html = fs.readFileSync(path.join(__dirname, '../index.html'), 'utf8');
const script = id => html.match(new RegExp(`<script id="${id}">([\\s\\S]*?)<\\/script>`))[1];
const browserTitle = script('browser-title');
const startupLanguage = script('startup-language');
const startup = script('startup-messages');

// The loading page also requests the release notes to show the app version.
// Answer that here, so that `fetchCatalog` only receives catalog requests.
function runStartup(document, fetchCatalog, {
    language = null, languages = ['en-US'], storageBlocked = false, window = {location: {port: ''}},
} = {}) {
    document.documentElement ??= {};
    document.title ??= 'BenchUp';
    const fetch = async url => url === 'assets/release-notes.json' ? {ok: false} : fetchCatalog(url);
    return vm.runInNewContext(browserTitle + startupLanguage + startup, {
        document, fetch, window, navigator: {languages},
        localStorage: {getItem() { if (storageBlocked) throw new Error('blocked'); return language; }},
        Math: {random: () => 0, floor: Math.floor}});
}

test('the mobile warning matches each catalog without activating the editor or fetching translations', () => {
    const warningMarkup = html.match(/<main id="desktop-required">([\s\S]*?)<\/main>/)[1];
    const english = warningMarkup.match(/<p>(.*?)<\/p>/)[1];
    for (const locale of ['en_US', 'es_419', 'fr_FR', 'it_IT', 'pt_BR', 'vi_VN', 'zh_CN']) {
        const paragraph = {textContent: english};
        const warning = {dataset: {}, querySelector: () => paragraph};
        const document = {documentElement: {}, getElementById(id) {
            assert.equal(id, 'desktop-required');
            return warning;
        }};
        vm.runInNewContext(startupLanguage + script('desktop-gate'), {
            document, navigator: {}, getComputedStyle: () => ({display: 'grid'}),
            localStorage: {getItem: () => locale},
        });
        assert.equal(warning.dataset.blocked, '');
        assert.equal(paragraph.textContent, require(`../assets/i18n/${locale}.json`)['web.desktop_required']);
    }
});

// Catalog text must not introduce destinations absent from the source message.
// Include bare domains and normalize full-width ASCII used to disguise addresses.
function assertSafeTranslation(source, translated, key) {
    assert.doesNotMatch(translated, /[\p{Cc}\p{Cf}]/gu, key);
    const references = text => text.normalize('NFKC').match(
        /\b[a-z][a-z\d+.-]*:\/\/[^\s<>"'，。；（）]+|\b(?:javascript|data|mailto):[^\s<>"'，。；（）]*|\b(?:[a-z\d](?:[a-z\d-]*[a-z\d])?\.)+[a-z]{2,63}\b/gi,
    ) || [];
    const allowed = new Set(references(source));
    for (const reference of references(translated)) {
        assert.ok(allowed.has(reference), `${key}: introduced address ${reference}`);
    }
}

test('translation safety rejects introduced destinations and hidden text controls', () => {
    for (const text of ['https://example.com/login', 'example.cn', 'ｗｗｗ．example．com',
        'javascript:alert(1)', 'data:text/html,test', 'Click\u202ehere', 'exam\u200bple.com']) {
        assert.throws(() => assertSafeTranslation('Open project', text, 'fixture'));
    }
    assertSafeTranslation('Visit https://example.com/help', '访问 https://example.com/help', 'fixture');
    assertSafeTranslation('Save .bup', '保存 .bup', 'fixture');
});

test('browser titles include a nonstandard port once across startup and project changes', async () => {
    for (const port of ['', '80', '443', '8060']) {
        const prefix = port === '8060' ? '8060 - ' : '';
        const document = {title: 'BenchUp', getElementById: () => ({setAttribute() {}})};
        const window = {location: {port}};
        const ready = runStartup(document, async () => ({ok: true, json: async () => catalog}), {window});
        assert.equal(document.title, prefix + 'BenchUp');
        await ready;
        assert.equal(document.title, prefix + catalog['web.initial_title']);
        for (const title of ['Workshop - BenchUp', 'Workshop - BenchUp', 'Desk - BenchUp', 'BenchUp']) {
            window.benchupSetTitle(title);
            assert.equal(document.title, prefix + title);
        }
    }
});

test('the browser shell uses English catalog messages while loading', async () => {
    const loading = {}, quote = {};
    const attributes = {};
    const canvas = {setAttribute: (name, value) => { attributes[name] = value; }};
    const document = {
        getElementById: id => ({'benchup-canvas': canvas, 'loading-label': loading, 'loading-quote': quote})[id],
    };
    await runStartup(document, async url => {
        assert.equal(url, 'assets/i18n/en_US.json');
        return {ok: true, json: async () => catalog};
    });
    assert.equal(document.title, 'Untitled model - BenchUp');
    assert.equal(attributes['aria-label'], 'BenchUp modeling workspace');
    assert.equal(loading.textContent, catalog['web.downloading']);
    assert.equal(quote.textContent, catalog['web.loading.01']);
});

test('a late catalog response leaves the open project title intact', async () => {
    const document = {
        getElementById: id => id === 'benchup-canvas' ? {setAttribute() {}} : null,
    };
    const window = {location: {port: '8060'}};
    const ready = runStartup(document, async () => ({ok: true, json: async () => catalog}), {window});
    window.benchupSetTitle('Workshop - BenchUp');
    await ready;
    assert.equal(document.title, '8060 - Workshop - BenchUp');
});

test('the loading screen respects the saved language before browser languages', async () => {
    const messages = require('../assets/i18n/it_IT.json');
    const loading = {}, quote = {};
    const document = {
        getElementById: id => ({'loading-label': loading, 'loading-quote': quote})[id] ?? {setAttribute() {}},
    };
    await runStartup(document, async url => {
        assert.equal(url, 'assets/i18n/it_IT.json');
        return {ok: true, json: async () => messages};
    }, {language: 'it_IT', languages: ['es-MX']});
    assert.equal(document.documentElement.lang, 'it-IT');
    assert.equal(loading.textContent, messages['web.downloading']);
    assert.equal(quote.textContent, messages['web.loading.01']);
});

test('browser language detection works without storage and avoids Traditional Chinese', async () => {
    for (const [languages, expected] of [[['pt-PT'], 'pt_BR'], [['zh-Hant-TW', 'es-MX'], 'es_419'],
        [['zh-Hans'], 'zh_CN'], [['de-DE'], 'en_US']]) {
        const requests = [];
        await runStartup({getElementById: () => ({setAttribute() {}})}, async url => {
            if (url.startsWith('assets/i18n/')) requests.push(url);
            return {ok: true, json: async () => catalog};
        }, {languages, storageBlocked: true});
        assert.deepEqual(requests, [`assets/i18n/${expected}.json`]);
    }
});

test('a missing translated startup catalog falls back to English', async () => {
    const requests = [];
    const document = {getElementById: () => ({setAttribute() {}})};
    await runStartup(document, async url => {
        if (url.startsWith('assets/i18n/')) requests.push(url);
        return {ok: url === 'assets/i18n/en_US.json', json: async () => catalog};
    }, {language: 'vi_VN'});
    assert.deepEqual(requests, ['assets/i18n/vi_VN.json', 'assets/i18n/en_US.json']);
});

for (const [language, file] of [['Chinese', 'zh_CN'], ['Brazilian Portuguese', 'pt_BR']]) {
    test(`${language} messages preserve English catalog keys and format arguments`, () => {
        const translated = require(`../assets/i18n/${file}.json`);
        assert.deepEqual(Object.keys(translated).sort(), Object.keys(catalog).sort());
        const argumentsOf = text => [...text.matchAll(/(?<!\{)\{([^{}]*)\}(?!\})/g)]
            .map(match => match[1]).sort();
        for (const [key, message] of Object.entries(catalog)) {
            assert.equal(typeof translated[key], typeof message, key);
            if (typeof message === 'string') {
                assert.deepEqual(argumentsOf(translated[key]), argumentsOf(message), key);
                assertSafeTranslation(message.replace(/[\n\r\t]/g, ''), translated[key].replace(/[\n\r\t]/g, ''), key);
            } else {
                assert.deepEqual(Object.keys(translated[key]).sort(), Object.keys(message).sort(), key);
                for (const [form, text] of Object.entries(message)) {
                    assert.deepEqual(argumentsOf(translated[key][form]), argumentsOf(text), `${key}.${form}`);
                    assertSafeTranslation(text.replace(/[\n\r\t]/g, ''), translated[key][form].replace(/[\n\r\t]/g, ''), `${key}.${form}`);
                }
            }
        }
    });
}

test('Chinese tool and material controls contain translated text', () => {
    const translated = require('../assets/i18n/zh_CN.json');
    // Catalog shape and placeholder checks alone also accept English copied
    // into another language. Guard the feature families that had such gaps.
    const families = /^(?:router\.|wood_glue\.|finish_settings\.|time_estimates\.router|orbit\.|space_mouse\.|scale_tool\.|core\.reference_images\.|app\.arc|app\.draw_arc$|app\.snap_only_visible|tools\.arc|measurement_tools\.(?:add_angle|adjust_angle|undefined_angle)|outliner\.angle_dimension$)/;
    for (const [key, message] of Object.entries(catalog)) {
        if (families.test(key) && typeof message === 'string' && /[A-Za-z]{3}/.test(message)) {
            assert.notEqual(translated[key], message, `${key}: untranslated English`);
        }
    }
});

test('runtime translations are formatted before being passed to Rust output macros', () => {
    const rustFiles = directory => fs.readdirSync(directory, {withFileTypes: true}).flatMap(entry => {
        const file = path.join(directory, entry.name);
        return entry.isDirectory() ? rustFiles(file) : entry.name.endsWith('.rs') ? [file] : [];
    });
    for (const file of rustFiles(path.join(__dirname, '../crates'))) {
        const source = fs.readFileSync(file, 'utf8');
        for (const [, key] of source.matchAll(/\btr!\(\s*"([^"]+)"/g)) {
            assert.ok(Object.hasOwn(catalog, key), `${file}: unknown message ${key}`);
        }
        // tr! now expands to a runtime expression; format-string positions require literals.
        assert.doesNotMatch(source,
            /\b(?:format|format_args|print|println|eprint|eprintln|panic)!\(\s*(?:benchup_core::)?tr!\(/,
            file);
        assert.doesNotMatch(source,
            /\b(?:write|writeln)!\(\s*[^,]+,\s*(?:benchup_core::)?tr!\(/,
            file);
    }
});
