// One worker per geometry revision. Source parsing and all exact solid work run
// there; selection requests are tiny and old-project jobs can be terminated.
const moduleURL = performance.getEntriesByType('resource').findLast(entry => /benchup-app-[^/]+\.js(?:\?|$)/.test(entry.name))?.name;
if (!moduleURL) throw new Error('Cannot locate the application module for measurements.');
const code = `
let ready;
async function load({source, compiled}) {
    const module = await import(${JSON.stringify(moduleURL)});
    await module.default({module_or_path: compiled});
    module.benchup_measurement_load(source);
    return module;
}
self.onmessage = async ({data}) => {
    try {
        if (data.source !== undefined) {
            ready = load(data);
            await ready;
            return;
        }
        const module = await ready;
        if (data.merge !== undefined) module.benchup_measurement_merge(data.merge);
        else self.postMessage({id: data.id, result: module.benchup_measure_selection(data.selected, data.context)});
    } catch (error) {
        self.postMessage({id: data.id, error: String(error)});
    }
};`;
const url=URL.createObjectURL(new Blob([code],{type:'text/javascript'}));
const worker=new Worker(url,{type:'module'});URL.revokeObjectURL(url);
let sequence=0;const pending=new Map();
const fail=error=>{for(const request of pending.values())request.reject(error);pending.clear()};
worker.onmessage=event=>{
 const message=event.data,request=pending.get(message.id);
 if(!request){if(message.error)fail(new Error(message.error));return}
 pending.delete(message.id);if(message.error)request.reject(new Error(message.error));else request.resolve(message.result);
};
worker.onerror=event=>fail(new Error(event.message||'Measurement worker failed.'));
worker.onmessageerror=()=>fail(new Error('Invalid measurement worker response.'));
try { worker.postMessage({source, compiled}); }
catch (error) { worker.terminate(); throw error; }
return {
 merge(source){worker.postMessage({merge:source})},
 request(selected,context){return new Promise((resolve,reject)=>{const id=++sequence;pending.set(id,{resolve,reject});worker.postMessage({id,selected,context})})},
 stop(){worker.terminate();fail(new Error('Measurement source replaced.'))}
};
