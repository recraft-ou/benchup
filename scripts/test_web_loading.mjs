// Run with node --test scripts/test_web_loading.mjs; no app build required.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';
import initializer from '../web/initializer.mjs';
import {fetchAsset, fetchCjkFont} from '../crates/benchup-app/src/web_assets.mjs';

const catalog = JSON.parse(readFileSync(new URL('../assets/i18n/en_US.json', import.meta.url)));
function setup(messages = Promise.resolve(catalog), lang = 'en-US') {
    const attributes = new Map();
    const properties = new Map();
    const bar = {
        setAttribute: (key, value) => attributes.set(key, value),
        removeAttribute: key => attributes.delete(key),
        style: {setProperty: (key, value) => properties.set(key, value)},
    };
    const label = {}, output = {}, size = {};
    const elements = new Map([
        ['loading-progress', bar], ['loading-label', label], ['loading-percent', output], ['loading-size', size],
    ]);
    const document = {documentElement: {lang}, getElementById: id => elements.get(id)};
    return {events: initializer({document, messages}), bar, label, output, size, elements, attributes, properties};
}

test('Trunk is configured to use the measured download initializer', () => {
    const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');
    assert.match(html, /<link[^>]+rel="rust"[^>]+data-initializer="web\/initializer.mjs"/);
    assert.match(html, /\.loading-progress\[data-determinate\]::after\s*\{[^}]*animation: none/);
});

test('the official badge stays beside the wordmark without WebGL', () => {
    const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');
    const overlay = html.split('<div id="loading">')[1].split('<script')[0];
    assert.equal(overlay.match(/<img[^>]*src="assets\/branding\/logo.svg"/g)?.length, 1);
    assert.match(overlay, /<\/figure>\s*<h1>\s*<img[^>]+>\s*<span>BenchUp/);
    const scene = readFileSync(new URL('../web/loading-joint.js', import.meta.url), 'utf8');
    const figure = {
        isConnected: true,
        querySelector: () => ({getContext: () => null}),
        querySelectorAll: () => [],
        remove() { this.isConnected = false; },
    };
    runInNewContext(scene, {document: {getElementById: id => id === 'loading-joint' ? figure : null}});
    assert.equal(figure.isConnected, false);
});

test('the percentage and size use the saved locale and clear when the total is unknown', async () => {
    const french = JSON.parse(readFileSync(new URL('../assets/i18n/fr_FR.json', import.meta.url)));
    const view = setup(Promise.resolve(french), 'fr-FR');
    await Promise.resolve();
    view.events.onProgress({current: 1_200_000, total: 4_800_000});
    assert.equal(view.label.textContent, 'Chargement de l’atelier…');
    assert.equal(view.output.textContent, '25\u00a0%');
    assert.match(view.size.textContent, /^1,2 \/ 4,8\sMo$/);
    view.events.onProgress({current: 2, total: 0});
    assert.equal(view.size.textContent, '');
    assert.equal(view.output.textContent, '');
    assert.equal(view.bar.title, '');
    assert.equal(view.attributes.has('aria-valuetext'), false);
});

test('the loader shows the current release version through the startup catalog', async () => {
    const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');
    assert.match(html, /rel="copy-file" href="assets\/release-notes\.json" data-target-path="assets"/);
    const browserTitle = html.match(/<script id="browser-title">([\s\S]*?)<\/script>/)[1];
    const startup = html.match(/<script id="startup-messages">([\s\S]*?)<\/script>/)[1];
    const french = JSON.parse(readFileSync(new URL('../assets/i18n/fr_FR.json', import.meta.url)));
    const releases = JSON.parse(readFileSync(new URL('../assets/release-notes.json', import.meta.url)));
    const version = {hidden: true};
    const nodes = {'benchup-canvas': {setAttribute() {}}, 'loading-label': {}, 'loading-version': version};
    await runInNewContext(browserTitle + startup, {
        window: {location: {port: ''}}, language: 'fr_FR', document: {title: 'BenchUp', getElementById: id => nodes[id]},
        fetch: async path => ({ok: true, json: async () => path === 'assets/release-notes.json' ? releases : french}),
    });
    assert.equal(version.hidden, false);
    assert.equal(version.textContent, french['app.version'].replace('{}', releases[0].version));
});

test('Trunk copies the lazy fonts, templates and SketchUp reader', () => {
    const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');
    assert.match(html, /rel="copy-file" href="assets\/fonts\/NotoSansSC-Regular\.otf" data-target-path="assets\/fonts"/);
    assert.match(html, /rel="copy-file" href="assets\/fonts\/NotoSansSC-UI\.otf" data-target-path="assets\/fonts"/);
    assert.match(html, /rel="copy-dir" href="assets\/start" data-target-path="assets\/start"/);
    assert.match(html, /rel="copy-dir" href="crates\/benchup-io\/vendor\/skp" data-target-path="assets\/skp"/);
    assert.match(html, /rel="copy-file" href="crates\/benchup-io\/src\/skp_adapter\.js" data-target-path="assets\/skp"/);
    assert.doesNotMatch(html, /rel="preload"[^>]+NotoSansSC/);
});

test('the editor and PDF exports share a pending font request and can retry a failure', async t => {
    const previousDocument = globalThis.document;
    globalThis.document = {baseURI: 'https://example.test/benchup/play/'};
    t.after(() => { globalThis.document = previousDocument; });
    const fetch = t.mock.method(globalThis, 'fetch', async () => ({ok: false}));
    fetch.mock.mockImplementationOnce(async () => ({
        ok: true, arrayBuffer: async () => new Uint8Array([1, 2, 3]).buffer,
    }), 1);

    const initial = fetchCjkFont(false);
    assert.equal(fetchCjkFont(false), initial);
    await assert.rejects(initial);
    assert.equal(fetch.mock.callCount(), 1);
    assert.deepEqual(await fetchCjkFont(false), new Uint8Array([1, 2, 3]));
    assert.equal(fetch.mock.callCount(), 2);
    assert.equal(fetch.mock.calls[1].arguments[0].href,
        'https://example.test/benchup/play/assets/fonts/NotoSansSC-UI.otf');
    await assert.rejects(fetchCjkFont(true));
    assert.equal(fetch.mock.calls[2].arguments[0].href,
        'https://example.test/benchup/play/assets/fonts/NotoSansSC-Regular.otf');
    await assert.rejects(fetchAsset('assets/start/box.webp'));
    assert.equal(fetch.mock.calls[3].arguments[0].href,
        'https://example.test/benchup/play/assets/start/box.webp');
});

test('the bar follows actual byte counts, then waits for the renderer at 100%', async () => {
    const view = setup();
    await Promise.resolve();
    view.events.onStart();
    assert.equal(view.attributes.has('aria-valuenow'), false);
    assert.equal(view.label.textContent, catalog['web.downloading']);
    view.events.onProgress({current: 1_000_000, total: 4_000_000});
    assert.equal(view.attributes.get('aria-valuenow'), '25');
    assert.equal(view.properties.get('--progress'), '25%');
    assert.equal(view.label.textContent, catalog['web.downloading']);
    assert.equal(view.output.textContent, '25%');
    assert.equal(view.size.textContent, '1.0 / 4.0 MB');
    assert.equal(view.attributes.get('aria-valuetext'), 'Downloading BenchUp… 25% (1.0 / 4.0 MB)');
    assert.equal(view.bar.title, view.attributes.get('aria-valuetext'));
    view.events.onProgress({current: 3_999_999, total: 4_000_000});
    assert.equal(view.attributes.get('aria-valuenow'), '99');
    view.events.onProgress({current: 4_000_000, total: 4_000_000});
    assert.equal(view.attributes.get('aria-valuenow'), '100');
    assert.equal(view.label.textContent, catalog['web.starting']);
    view.events.onSuccess();
    assert.equal(view.output.textContent, '100%');
    assert.equal(view.attributes.has('aria-valuetext'), false);
    assert.equal(view.size.textContent, '4.0 / 4.0 MB');
    assert.equal(view.elements.size, 4, 'Rust owns removal after GPU startup');
});

test('cached downloads can complete in a single callback', async () => {
    const view = setup();
    await Promise.resolve();
    view.events.onProgress({current: 49_260_858, total: 49_260_858});
    assert.equal(view.size.textContent, '49.3 / 49.3 MB');
    assert.equal(view.attributes.get('aria-valuenow'), '100');
    assert.equal(view.label.textContent, catalog['web.starting']);
});

test('unknown sizes stay indeterminate and invalid values never become percentages', async () => {
    const view = setup();
    await Promise.resolve();
    for (const total of [0, undefined, NaN, Infinity, -1]) {
        view.events.onProgress({current: 50, total});
        assert.equal(view.attributes.has('aria-valuenow'), false);
        assert.equal(view.label.textContent, catalog['web.downloading']);
    }
    for (const current of [-1, NaN, Infinity]) {
        view.events.onProgress({current, total: 100});
        assert.equal(view.attributes.get('aria-valuenow'), '0');
    }
});

test('late translations retain the latest download or failure state', async () => {
    let resolve;
    const view = setup(new Promise(done => { resolve = done; }));
    view.events.onProgress({current: 50, total: 100});
    assert.equal(view.output.textContent, '50%');
    resolve(catalog);
    await Promise.resolve();
    assert.equal(view.output.textContent, '50%');
    assert.equal(view.label.textContent, catalog['web.downloading']);
    view.events.onFailure(new Error('private diagnostic'));
    assert.equal(view.bar.hidden, true);
    assert.equal(view.attributes.has('aria-valuenow'), false);
    assert.equal(view.output.textContent, '');
    assert.equal(view.size.textContent, '');
    assert.equal(view.label.textContent, catalog['web.download_failed']);
});

test('a failure before translations arrive is still reported when they load', async () => {
    let resolve;
    const view = setup(new Promise(done => { resolve = done; }));
    view.events.onFailure();
    resolve(catalog);
    await Promise.resolve();
    assert.equal(view.bar.hidden, true);
    assert.equal(view.output.textContent, '');
    assert.equal(view.size.textContent, '');
    assert.equal(view.label.textContent, catalog['web.download_failed']);
});

test('late callbacks leave renderer errors and the running app untouched', async () => {
    const view = setup();
    view.elements.clear();
    view.events.onProgress({current: 100, total: 100});
    view.events.onFailure();
    await Promise.resolve();
    assert.equal(view.label.textContent, undefined);
});

test('all supported catalogs translate startup progress and preserve placeholders', () => {
    const keys = ['web.downloading', 'web.download_progress', 'web.starting', 'web.download_failed'];
    for (const language of ['es_419', 'fr_FR', 'it_IT', 'pt_BR', 'vi_VN', 'zh_CN']) {
        const translated = JSON.parse(readFileSync(new URL(`../assets/i18n/${language}.json`, import.meta.url)));
        for (const key of keys) {
            assert.ok(translated[key], `${language}: ${key}`);
            assert.notEqual(translated[key], catalog[key]);
            const placeholders = text => [...text.matchAll(/\{\w+\}/g)].map(match => match[0]).sort();
            assert.deepEqual(placeholders(translated[key]), placeholders(catalog[key]));
        }
    }
});
