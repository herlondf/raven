<script lang="ts" module>
  // Ícones Phosphor (MIT, phosphoricons.com), estilo regular, embutidos no app.
  import i0 from "@phosphor-icons/core/regular/paper-plane-tilt.svg?raw";
  import i1 from "@phosphor-icons/core/regular/stack.svg?raw";
  import i2 from "@phosphor-icons/core/regular/play-circle.svg?raw";
  import i3 from "@phosphor-icons/core/regular/hard-drives.svg?raw";
  import i4 from "@phosphor-icons/core/regular/webhooks-logo.svg?raw";
  import i5 from "@phosphor-icons/core/regular/heartbeat.svg?raw";
  import i6 from "@phosphor-icons/core/regular/clock-counter-clockwise.svg?raw";
  import i7 from "@phosphor-icons/core/regular/gear-six.svg?raw";
  import i8 from "@phosphor-icons/core/regular/check.svg?raw";
  import i9 from "@phosphor-icons/core/regular/x.svg?raw";
  import i10 from "@phosphor-icons/core/regular/plus.svg?raw";
  import i11 from "@phosphor-icons/core/regular/folder-simple-plus.svg?raw";
  import i12 from "@phosphor-icons/core/regular/play.svg?raw";
  import i13 from "@phosphor-icons/core/regular/pencil-simple.svg?raw";
  import i14 from "@phosphor-icons/core/regular/arrows-left-right.svg?raw";
  import i15 from "@phosphor-icons/core/regular/dots-three.svg?raw";
  import i16 from "@phosphor-icons/core/regular/magnifying-glass.svg?raw";
  import i17 from "@phosphor-icons/core/regular/command.svg?raw";
  import i18 from "@phosphor-icons/core/regular/folder-simple.svg?raw";
  import i19 from "@phosphor-icons/core/regular/folder-open.svg?raw";
  import i20 from "@phosphor-icons/core/regular/file.svg?raw";
  import i21 from "@phosphor-icons/core/regular/file-plus.svg?raw";
  import i22 from "@phosphor-icons/core/regular/download-simple.svg?raw";
  import i23 from "@phosphor-icons/core/regular/upload-simple.svg?raw";
  import i24 from "@phosphor-icons/core/regular/copy.svg?raw";
  import i25 from "@phosphor-icons/core/regular/trash.svg?raw";
  import i26 from "@phosphor-icons/core/regular/caret-down.svg?raw";
  import i27 from "@phosphor-icons/core/regular/caret-right.svg?raw";
  import i28 from "@phosphor-icons/core/regular/sun.svg?raw";
  import i29 from "@phosphor-icons/core/regular/moon.svg?raw";
  import i30 from "@phosphor-icons/core/regular/monitor.svg?raw";
  import i31 from "@phosphor-icons/core/regular/robot.svg?raw";
  import i32 from "@phosphor-icons/core/regular/record.svg?raw";
  import i33 from "@phosphor-icons/core/regular/stop.svg?raw";
  import i34 from "@phosphor-icons/core/regular/check-circle.svg?raw";
  import i35 from "@phosphor-icons/core/regular/x-circle.svg?raw";
  import i36 from "@phosphor-icons/core/regular/warning.svg?raw";
  import i37 from "@phosphor-icons/core/regular/lightning.svg?raw";
  import i38 from "@phosphor-icons/core/regular/cookie.svg?raw";
  import i39 from "@phosphor-icons/core/regular/key.svg?raw";
  import i40 from "@phosphor-icons/core/regular/code.svg?raw";
  import i41 from "@phosphor-icons/core/regular/lock-simple.svg?raw";
  import i42 from "@phosphor-icons/core/regular/arrow-clockwise.svg?raw";
  import i43 from "@phosphor-icons/core/regular/square-split-horizontal.svg?raw";
  import i44 from "@phosphor-icons/core/regular/square-split-vertical.svg?raw";
  import i45 from "@phosphor-icons/core/regular/funnel.svg?raw";
  import i46 from "@phosphor-icons/core/regular/eye.svg?raw";
  import i47 from "@phosphor-icons/core/regular/eye-slash.svg?raw";
  import i48 from "@phosphor-icons/core/regular/link-simple.svg?raw";
  import i49 from "@phosphor-icons/core/regular/git-branch.svg?raw";
  import i50 from "@phosphor-icons/core/regular/terminal-window.svg?raw";
  import i51 from "@phosphor-icons/core/regular/sparkle.svg?raw";
  import i52 from "@phosphor-icons/core/regular/plugs-connected.svg?raw";
  import i53 from "@phosphor-icons/core/regular/broadcast.svg?raw";
  import i54 from "@phosphor-icons/core/regular/arrow-square-out.svg?raw";
  import i55 from "@phosphor-icons/core/regular/arrow-counter-clockwise.svg?raw";
  import i56 from "@phosphor-icons/core/regular/copy-simple.svg?raw";
  import i57 from "@phosphor-icons/core/regular/keyboard.svg?raw";
  import i58 from "@phosphor-icons/core/regular/globe-simple.svg?raw";
  import i59 from "@phosphor-icons/core/regular/book-open.svg?raw";
  import i60 from "@phosphor-icons/core/regular/plus-circle.svg?raw";
  import i61 from "@phosphor-icons/core/regular/feather.svg?raw";
  import i62 from "@phosphor-icons/core/regular/floppy-disk.svg?raw";
  import i63 from "@phosphor-icons/core/regular/paper-plane-right.svg?raw";
  import i64 from "@phosphor-icons/core/regular/clock.svg?raw";
  import i65 from "@phosphor-icons/core/regular/database.svg?raw";
  import i66 from "@phosphor-icons/core/regular/list.svg?raw";
  import i67 from "@phosphor-icons/core/regular/squares-four.svg?raw";
  import i68 from "@phosphor-icons/core/regular/arrows-out-simple.svg?raw";
  import i69 from "@phosphor-icons/core/regular/info.svg?raw";
  import i70 from "@phosphor-icons/core/regular/cloud-slash.svg?raw";
  import i71 from "@phosphor-icons/core/regular/chart-line.svg?raw";
  import i72 from "@phosphor-icons/core/regular/tree-structure.svg?raw";
  import i73 from "@phosphor-icons/core/regular/file-text.svg?raw";
  import i74 from "@phosphor-icons/core/regular/caret-up-down.svg?raw";
  import i75 from "@phosphor-icons/core/regular/monitor.svg?raw";
  import i76 from "@phosphor-icons/core/regular/arrow-down-left.svg?raw";
  import i79 from "@phosphor-icons/core/regular/google-logo.svg?raw";
  import i80 from "@phosphor-icons/core/regular/cloud-check.svg?raw";
  import i81 from "@phosphor-icons/core/regular/cloud-arrow-up.svg?raw";
  import i83 from "@phosphor-icons/core/regular/lock-simple-open.svg?raw";
  import i84 from "@phosphor-icons/core/regular/user-circle.svg?raw";
  import i85 from "@phosphor-icons/core/regular/sign-out.svg?raw";
  import i86 from "@phosphor-icons/core/regular/shield-check.svg?raw";
  import i87 from "@phosphor-icons/core/regular/magic-wand.svg?raw";
  import i88 from "@phosphor-icons/core/regular/paperclip.svg?raw";
  import i89 from "@phosphor-icons/core/regular/chat-circle-dots.svg?raw";
  import i90 from "@phosphor-icons/core/regular/lightbulb.svg?raw";
  import i91 from "@phosphor-icons/core/regular/arrow-right.svg?raw";
  import i92 from "@phosphor-icons/core/regular/arrow-left.svg?raw";

  export const ICONS: Record<string, string> = {
    "requests": i0,
    "environments": i1,
    "runner": i2,
    "mock": i3,
    "webhook": i4,
    "monitors": i5,
    "history": i6,
    "settings": i7,
    "check": i8,
    "x": i9,
    "plus": i10,
    "folder-plus": i11,
    "play": i12,
    "pencil": i13,
    "switch": i14,
    "more": i15,
    "search": i16,
    "command": i17,
    "folder": i18,
    "folder-open": i19,
    "file": i20,
    "file-plus": i21,
    "import": i22,
    "export": i23,
    "copy": i24,
    "trash": i25,
    "caret-down": i26,
    "caret-right": i27,
    "sun": i28,
    "moon": i29,
    "monitor": i30,
    "robot": i31,
    "record": i32,
    "stop": i33,
    "check-circle": i34,
    "x-circle": i35,
    "warning": i36,
    "lightning": i37,
    "cookie": i38,
    "key": i39,
    "code": i40,
    "lock": i41,
    "refresh": i42,
    "split-h": i43,
    "split-v": i44,
    "funnel": i45,
    "eye": i46,
    "eye-off": i47,
    "link": i48,
    "git": i49,
    "terminal": i50,
    "sparkle": i51,
    "plug": i52,
    "broadcast": i53,
    "arrow-up-right": i54,
    "undo": i55,
    "duplicate": i56,
    "keyboard": i57,
    "globe": i58,
    "book": i59,
    "plus-circle": i60,
    "feather": i61,
    "save": i62,
    "send": i63,
    "clock": i64,
    "database": i65,
    "list": i66,
    "grid": i67,
    "arrows-out": i68,
    "info": i69,
    "cloud-x": i70,
    "chart": i71,
    "tree-structure": i72,
    "file-text": i73,
    "caret-up-down": i74,
    "desktop": i75,
    "arrow-down-left": i76,
    "google": i79,
    "cloud-check": i80,
    "cloud-arrow": i81,
    "lock-open": i83,
    "user": i84,
    "sign-out": i85,
    "shield": i86,
    "wand": i87,
    "paperclip": i88,
    "chat": i89,
    "lightbulb": i90,
    "arrow-right": i91,
    "arrow-left": i92,
  };
</script>

<script lang="ts">
  let { name, size = 18 }: { name: string; size?: number } = $props();
  const svg = $derived((ICONS[name] ?? "").replace("<svg ", `<svg width="${size}" height="${size}" aria-hidden="true" `));
</script>

<span class="icon-svg" style:width="{size}px" style:height="{size}px">{@html svg}</span>

<style>
  .icon-svg {
    display: inline-flex;
    flex: none;
    vertical-align: middle;
  }
</style>
