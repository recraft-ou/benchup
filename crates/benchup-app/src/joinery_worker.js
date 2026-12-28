// Use the already compiled module, just as the measurement and PDF workers do.
const moduleURL = performance.getEntriesByType('resource')
    .findLast(entry => /benchup-app-[^/]+\.js(?:\?|$)/.test(entry.name))?.name;
if (!moduleURL) throw new Error('Missing application module');
const code = `
self.onmessage = async ({data}) => {
    try {
        const module = await import(${JSON.stringify(moduleURL)});
        await module.default({module_or_path: data.compiled});
        self.postMessage({result: module.benchup_joint_preview(data.source, data.language)});
    } catch (error) {
        self.postMessage({error: String(error)});
    }
};`;
const url = URL.createObjectURL(new Blob([code], {type: 'text/javascript'}));
let worker;
try { worker = new Worker(url, {type: 'module'}); }
finally { URL.revokeObjectURL(url); }
let timer;
return new Promise((resolve, reject) => {
    timer = setTimeout(() => reject(new Error('Joint preview timeout')), 120000);
    worker.onmessage = ({data}) => data.error ? reject(data.error) : resolve(data.result);
    worker.onerror = worker.onmessageerror = reject;
    worker.postMessage({source, language, compiled});
}).finally(() => {
    clearTimeout(timer);
    worker.terminate();
});
