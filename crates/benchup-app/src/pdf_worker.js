// Instantiate the already compiled module in a dedicated worker, keeping the loading
// indicator and input handling responsive during exact layout and PDF encoding.
const resources = performance.getEntriesByType('resource');
const moduleURL = resources.findLast(entry => /benchup-app-[^/]+\.js(?:\?|$)/.test(entry.name))?.name;
if (!moduleURL) throw new Error('Could not load the PDF generator. Please reload and try again.');
const code = `
self.onmessage = async event => {
    try {
        const {source, language, font, compiled} = event.data;
        const module = await import(${JSON.stringify(moduleURL)});
        await module.default({module_or_path: compiled});
        const bytes = Uint8Array.from(module.benchup_generate_pdf(source, language, font));
        self.postMessage({bytes}, [bytes.buffer]);
    } catch (error) { self.postMessage({error: String(error)}); }
};`;
const url = URL.createObjectURL(new Blob([code], {type: 'text/javascript'}));
let worker;
try { worker = new Worker(url, {type: 'module'}); }
finally { URL.revokeObjectURL(url); }
return new Promise((resolve, reject) => {
    const finish = (error, bytes) => {
        clearTimeout(timer);
        worker.terminate();
        if (error) reject(new Error(error)); else resolve(bytes);
    };
    const timer = setTimeout(() => finish('PDF generation timed out. Please try again.'), 120000);
    worker.onmessage = event => finish(event.data.error, event.data.bytes);
    worker.onerror = event => finish(event.message || 'Could not generate the PDF.');
    worker.onmessageerror = () => finish('Could not read the generated PDF.');
    try { worker.postMessage({source, language, font, compiled}, font ? [font.buffer] : []); }
    catch (error) { finish(String(error)); }
});
