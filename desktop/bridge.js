"use strict";

// The host accepts one UTF-8 JSON line per request, up to 256 KiB.
// Validate before enqueueing. The native host drops oversized frames.
function createDesktopBridge(host) {
 const encoder = new TextEncoder();
 const pending = new Map();
 let sequence = 0;

 host.addEventListener("message", ({data: reply}) => {
  const request = pending.get(reply?.id);
  if (!request) return;
  pending.delete(reply.id);
  if (reply.error != null) request.reject(new Error(reply.error));
  else request.resolve(reply.data);
 });

 function rpc(cmd, fields = {}) {
  return new Promise((resolve, reject) => {
   const id = ++sequence;
   const text = JSON.stringify({...fields, cmd, id});
   if (encoder.encode(text).length > 256 * 1024) {
    throw new Error(t("请求过大，请缩短内容或减少附件。", "Request too large. Shorten the text or remove attachments."));
   }
   pending.set(id, {resolve, reject});
   try {
    host.postMessage(text);
   } catch (error) {
    pending.delete(id);
    reject(error);
   }
  });
 }

 // This native-only notification has no response and must never own a pending id.
 function frameTheme(dark) {
  if (typeof host.postMessageWithAdditionalObjects === "function") {
   host.postMessage(JSON.stringify({cmd:"frameTheme", dark}));
  }
 }
 return {rpc, frameTheme};
}
const {rpc, frameTheme} = createDesktopBridge(window.chrome.webview);
