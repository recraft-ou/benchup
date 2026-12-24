const fonts = new Map();

export async function fetchAsset(path) {
    // The document and the WASM bindings live in different directories.
    // Use the editor base URL so hosted and local builds resolve the same asset.
    const response = await fetch(new URL(path, document.baseURI));
    if (!response.ok) throw new Error(`Editor asset unavailable: ${path}`);
    return new Uint8Array(await response.arrayBuffer());
}

export function fetchCjkFont(full) {
    if (!fonts.has(full)) {
        const file = full ? 'NotoSansSC-Regular.otf' : 'NotoSansSC-UI.otf';
        fonts.set(full, fetchAsset(`assets/fonts/${file}`).finally(() => fonts.delete(full)));
    }
    return fonts.get(full);
}
