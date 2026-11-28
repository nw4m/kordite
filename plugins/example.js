/**
 * @name Example Plugin
 * @description shows how to write a kordite plugin
 * @version 1.0.0
 */

// kordite exposes a global `kordite` object
// API is intentionally similar to vencord so porting plugins is easier

// hook into incoming messages
kordite.onMessage(function(ctx) {
    // ctx.author   - sender username
    // ctx.content  - message text
    // ctx.channelId - channel id
    // ctx.cancel() - hide the message

    // example: hide messages containing a word
    if (ctx.content.includes("badword")) {
        ctx.cancel();
        return;
    }

    // example: add a prefix to all messages from a specific user
    if (ctx.author === "somebot") {
        ctx.content = "[bot] " + ctx.content;
    }
});

// hook into messages you're about to send
kordite.onSend(function(content) {
    // example: replace shortcut with emoji
    return content.replace(":shrug:", "¯\\_(ツ)_/¯");
});

// listen to raw gateway events
kordite.onEvent("MESSAGE_CREATE", function(data) {
    // data is the raw discord payload
    console.log("new message in", data.channel_id);
});
