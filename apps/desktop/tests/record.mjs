import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

// Capture only this isolated Chromium page. The optional output is a silent
// screencast of an actual Playwright run, using the frame delivery timestamps.
export async function record(page, output) {
  if (!process.env.ARGUS_RECORD) return () => {};
  const folder = resolve(
    "..",
    "..",
    "target",
    "screencast",
    Date.now().toString(),
  );
  mkdirSync(folder, { recursive: true });
  const session = await page.context().newCDPSession(page);
  const frames = [];
  session.on("Page.screencastFrame", ({ data, metadata, sessionId }) => {
    const filename = frames.length + ".jpg";
    writeFileSync(resolve(folder, filename), Buffer.from(data, "base64"));
    frames.push({ filename, time: metadata.timestamp });
    void session.send("Page.screencastFrameAck", { sessionId }).catch(() => {});
  });
  await session.send("Page.startScreencast", {
    format: "jpeg",
    quality: 91,
    everyNthFrame: 1,
  });
  return async () => {
    await session.send("Page.stopScreencast");
    await session.detach();
    if (!frames.length) throw Error("No graph frames");
    const manifest = frames
      .map(
        (f, i) =>
          "file " +
          f.filename +
          "\nduration " +
          (frames[i + 1] ? Math.max(0.04, frames[i + 1].time - f.time) : 1),
      )
      .join("\n");
    writeFileSync(
      resolve(folder, "frames.txt"),
      manifest + "\nfile " + frames.at(-1).filename + "\n",
    );
    execFileSync(
      "ffmpeg",
      [
        "-loglevel",
        "error",
        "-y",
        "-f",
        "concat",
        "-i",
        "frames.txt",
        "-vf",
        "fps=24,format=yuv420p",
        "-c:v",
        "libx264",
        "-crf",
        "18",
        "-movflags",
        "+faststart",
        output,
      ],
      { cwd: folder },
    );
    console.log("Captured graph interactions", frames.length);
  };
}
