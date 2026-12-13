// Files on an edit link (ADR 0065): images and Markdown files dropped or
// pasted on the canvas land as they do on the desktop, and their bytes go up
// to the share server (POST /docs/:id/assets). The live canvas then names
// each file's hash, the desktop writes the file into its space folder, and
// other browsers fetch it (GET /assets/:hash), as this one fetches the files
// the desktop adds.

const MEGABYTE = 1024 * 1024;

/**
 * Wires drops on `canvas` and the viewer's uploads and fetches. `api` gives
 * the doc id and the connection token of the moment; `tell` shows a short
 * note and `fail` an error that stays.
 */
export function wireFiles({ viewer, canvas, api, tell, fail }) {
  const most = viewer.max_upload_bytes();
  let uploading = 0;
  /** Why files of the last drop were left out, said again once the rest are up. */
  let leftOut = null;

  /** Hands `files` to the viewer at (`x`, `y`), or where a paste lands. */
  async function add(files, x, y) {
    if (!files.length) return;
    if (!viewer.can_edit()) return tell("This link cannot add files to the canvas.");
    const large = files.filter((file) => file.size > most);
    const taken = files.filter((file) => file.size <= most);
    const contents = await Promise.all(taken.map(async (file) => new Uint8Array(await file.arrayBuffer())));
    const left = viewer.drop_files(
      taken.map((file) => file.name),
      contents,
      x,
      y,
    );
    if (large.length) {
      const names = large.map((file) => file.name).join(", ");
      fail(`${names} ${large.length > 1 ? "are" : "is"} larger than ${most / MEGABYTE} MB, the most a file can be.`);
    } else if (left.length) {
      leftOut = "Only images and Markdown files can be added to the canvas.";
      tell(leftOut);
    }
  }

  canvas.addEventListener("dragover", (event) => {
    if (!event.dataTransfer?.types.includes("Files")) return;
    // Taken here even when it is refused, so the browser does not leave the
    // canvas to open the file.
    event.preventDefault();
    event.dataTransfer.dropEffect = viewer.can_edit() ? "copy" : "none";
  });
  canvas.addEventListener("drop", (event) => {
    if (!event.dataTransfer?.types.includes("Files")) return;
    event.preventDefault();
    const rect = canvas.getBoundingClientRect();
    add([...event.dataTransfer.files], event.clientX - rect.left, event.clientY - rect.top);
  });

  async function upload({ file, type, bytes }) {
    const { docId, token } = api();
    uploading += 1;
    tell(uploading > 1 ? `Uploading ${uploading} files…` : "Uploading the file…");
    try {
      const res = await fetch(`/docs/${encodeURIComponent(docId)}/assets`, {
        method: "POST",
        headers: { authorization: `Bearer ${token}`, "content-type": type },
        body: bytes,
      });
      const answer = await res.json().catch(() => ({}));
      if (res.status === 413) throw new Error(`it is larger than ${most / MEGABYTE} MB`);
      if (!res.ok || !answer.assetId) throw new Error(answer.error || res.statusText);
      viewer.asset_uploaded(file, answer.assetId);
      uploading -= 1;
      if (uploading) tell(`Uploading ${uploading} files…`);
      else tell(leftOut ?? "Added to the canvas for everyone.");
      if (!uploading) leftOut = null;
    } catch (error) {
      uploading -= 1;
      fail(`A file was not uploaded, so only you can see it: ${error.message}`);
    }
  }

  async function download({ file, hash }) {
    try {
      const res = await fetch(`/assets/${hash}`);
      if (!res.ok) throw new Error(res.statusText);
      viewer.asset_fetched(file, hash, new Uint8Array(await res.arrayBuffer()));
    } catch (error) {
      console.warn(`file ${file}:`, error);
      viewer.asset_fetch_failed(file, hash);
    }
  }

  return {
    /** Files the clipboard pasted, landing where a paste does. */
    paste(files) {
      add(files);
    },
    /** Starts the uploads and fetches the viewer asked for. Call it each frame. */
    flush() {
      for (const job of viewer.take_asset_uploads()) upload(job);
      for (const job of viewer.take_asset_fetches()) download(job);
    },
  };
}
