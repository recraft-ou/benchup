export const readerFiles = ['fflate.cjs', 'earcut.cjs', 'flatbuffers.js', 'openskp.cjs', 'skp_adapter.js'];

export function assembleReader([fflate, earcut, flatbuffers, openskp, adapter]) {
    const commonJs = source => `(function() {
        var exports = {}, module = {exports};
        var require = name => benchupModules[name];
        ${source}
        return module.exports;
    })()`;
    return `var benchupModules = {};
        benchupModules.fflate = ${commonJs(fflate)};
        benchupModules.earcut = ${commonJs(earcut)};
        benchupModules.flatbuffers = (function() {
            ${flatbuffers}
            return flatbuffers;
        })();
        benchupModules.openskp = ${commonJs(openskp)};
        ${adapter}
    `;
}

let reader;

export function loadReader() {
    // Resolve against the editor page because the bindings live in a snippets directory.
    const base = new URL('assets/skp/', document.baseURI);
    return reader ??= Promise.all(readerFiles.map(async file => {
        const response = await fetch(new URL(file, base));
        if (!response.ok) throw new Error('SketchUp reader asset unavailable');
        return response.text();
    })).then(assembleReader).catch(() => {
        reader = undefined;
        throw new Error('benchup.skp.worker_failed');
    });
}

export async function readSketchUp(bytes) {
    const source = await loadReader();
    return runWorker(source, bytes);
}

export function runWorker(source, bytes, {URL, Blob, Worker} = globalThis) {
    return new Promise((resolve, reject) => {
        const body = source + `\nonmessage = event => {
            try { postMessage({model: benchupImport(new Uint8Array(event.data))}); }
            catch (error) { postMessage({error: error.message || String(error)}); }
        };`;
        const url = URL.createObjectURL(new Blob([body], {type: 'text/javascript'}));
        let worker;
        const cleanup = () => {
            worker?.terminate();
            URL.revokeObjectURL(url);
        };
        try {
            worker = new Worker(url);
            worker.onmessage = event => {
                cleanup();
                if (event.data.error) reject(new Error(event.data.error));
                else resolve(event.data.model);
            };
            worker.onerror = event => {
                cleanup();
                reject(new Error(event.message || 'benchup.skp.worker_failed'));
            };
            worker.onmessageerror = () => {
                cleanup();
                reject(new Error('benchup.skp.worker_message'));
            };
            worker.postMessage(bytes.buffer, [bytes.buffer]);
        } catch (error) {
            cleanup();
            reject(error);
        }
    });
}
