"use strict";

// The host accepts one UTF-8 JSON line per request, up to 256 KiB.
// Validate before enqueueing. The native host drops oversized frames.
function createDesktopBridge(host) {
 const encoder = new TextEncoder();
 const pending = new Map();
 let sequence = 0;

 host.addEventListener("message", ({data: reply}) => {
  if(reply?.event==="openTasks"){
   window.dispatchEvent(new Event("mone-tasks"));return;
  }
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
 function notifyCompletion(done){
  if(typeof host.postMessageWithAdditionalObjects!=="function"||!done.some(x=>x.status!=="stopped"))return;
  host.postMessage(JSON.stringify({cmd:"taskNotice",english:state.lang==="en",
   failed:done.some(x=>x.status==="failed"),review:done.some(x=>x.status==="review")}));
 }
 return {rpc, frameTheme, notifyCompletion};
}
const {rpc, frameTheme, notifyCompletion} = createDesktopBridge(window.chrome.webview);
