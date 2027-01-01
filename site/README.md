# Search and AI discovery

The landing page serves woodworking use cases and application facts as static HTML, with SoftwareApplication JSON-LD, canonical and social metadata. Keep these facts consistent with the app and `llms.txt` when capabilities change. `llms.txt` is an optional summary for tools that read it; it is not an indexing requirement or a ranking signal guaranteed by search providers.

The Pages workflow stages `index.html`, `styles.css`, `sitemap.xml`, `robots.txt`, and `llms.txt` using `scripts/stage_site.py`. All public URLs remain under `https://zerobuck3d.github.io/benchup/`; staging does not rewrite links for forks or custom domains. The sitemap lists the informational landing page; the interactive WebAssembly editor is linked from that page.

The landing page plays the approved English demo from `media/benchup-demo.mp4`. Update the poster, captions, duration and download size when replacing the video. Staging copies `site/media/` to `dist/site/media/`. Keep render intermediates in the ignored `scripts/video/output/` directory.

The repository README uses a GitHub video attachment as the `<video>` source. Keep the linked poster inside the element, with a blank line on either side so Markdown readers that skip HTML can show it. Link the poster to the published MP4. A bare GitHub attachment URL can return 404 in GitHub Mobile. When updating the demo, check inline playback on GitHub and open the poster link separately.

Typography uses the self-hosted Manrope variable font in `fonts/`, distributed under the included SIL Open Font License. Staging copies this directory alongside the stylesheet; the page preloads the font and uses `font-display: swap` with system fallbacks.

Crawlers only consult robots.txt at the origin root. On the project site at https://zerobuck3d.github.io/benchup/, the staged /benchup/robots.txt is informational; effective crawl rules must be maintained at https://zerobuck3d.github.io/robots.txt in the organization Pages repository. Do not block search crawlers there. No special AI directive is required: the wildcard rule permits all crawlers without distinguishing search from training crawlers.

After publication, verify the canonical URL and discovery files on the live site. The site owner can verify ownership in Google Search Console and Bing Webmaster Tools, submit the sitemap URL, and request indexing of the landing page. These steps require the owner's accounts; repository changes do not submit the site automatically. Indexing, citations, and recommendations remain at each provider's discretion.

Validate staging without compiling the app:

```sh
python3 -m unittest discover -s scripts -p 'test_stage_site.py'
```
