<script lang="ts">
  // A device's connection as a coloured dot (`.status-dot` in app.css,
  // lib/deviceStatus.ts). One rule wherever it shows: the dot is an image
  // that says the state in words, for screen readers and as its tooltip,
  // since its colour alone tells nothing to someone who cannot see it.
  import type { DeviceLevel } from './lib/deviceStatus';

  let {
    level,
    label,
  }: {
    level: DeviceLevel;
    /** The state in words, e.g. "Connected" or "Box: Connected". */
    label: string;
  } = $props();
</script>

<span class="status-dot" data-level={level} role="img" aria-label={label} title={label}></span>
