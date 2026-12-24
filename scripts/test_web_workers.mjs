import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {Worker as NodeWorker} from 'node:worker_threads';

const bindings = `
let model;
export default async function ({module_or_path}) {
    if (!(module_or_path instanceof WebAssembly.Module)) throw new Error('Expected compiled WASM');
    await WebAssembly.instantiate(module_or_path);
}
export function benchup_generate_pdf(source, language, font) {
    return new TextEncoder().encode(source + ':' + language + ':' + font[0]);
}
export function benchup_measurement_load(source) { model = source; }
export function benchup_measurement_merge(source) { model += source; }
export function benchup_measure_selection(selected, context) { return model + selected + context; }
`;
const moduleUrl = `data:text/javascript;base64,${Buffer.from(bindings).toString('base64')}#benchup-app-fixture.js`;
const compiled = new WebAssembly.Module(Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0));

function workerBody(file, args) {
    const code = readFileSync(new URL(`../crates/benchup-app/src/${file}`, import.meta.url), 'utf8');
    const blobs = new Map();
    const url = {
        createObjectURL(blob) { blobs.set('blob:test', blob); return 'blob:test'; },
        revokeObjectURL(key) { blobs.delete(key); },
    };
    const performance = {getEntriesByType: () => [{name: moduleUrl}]};

    class Worker {
        constructor(key) {
            this.ready = blobs.get(key).text().then(source => {
                const worker = new NodeWorker(`
                    const {parentPort} = require('node:worker_threads');
                    globalThis.self = {postMessage: (...args) => parentPort.postMessage(...args)};
                    ${source}
                    parentPort.on('message', data => self.onmessage({data}));
                `, {eval: true});
                worker.on('message', data => this.onmessage({data}));
                worker.on('error', error => this.onerror(error));
                return worker;
            });
        }
        postMessage(...args) { this.ready.then(worker => worker.postMessage(...args)); }
        terminate() { this.ready.then(worker => worker.terminate()); }
    }

    const launch = new Function(...args, 'URL', 'Worker', 'performance', code);
    return (...params) => launch(...params, url, Worker, performance);
}

test('PDF worker instantiates the supplied module and receives the chosen font', async () => {
    const launch = workerBody('pdf_worker.js', ['source', 'language', 'font', 'compiled']);
    const font = Uint8Array.of(7);
    const bytes = await launch('plan', 'zh_CN', font, compiled);
    assert.equal(new TextDecoder().decode(bytes), 'plan:zh_CN:7');
    assert.equal(font.byteLength, 0, 'font bytes were transferred');
});

test('measurement worker uses the supplied module for queued requests and merges', async () => {
    const launch = workerBody('selection_measurement_worker.js', ['source', 'compiled']);
    const client = launch('root', compiled);
    try {
        client.merge('+part');
        assert.equal(await client.request(':faces', ':area'), 'root+part:faces:area');
        assert.equal(await client.request(':edges', ':length'), 'root+part:edges:length');
    } finally {
        client.stop();
    }
});
