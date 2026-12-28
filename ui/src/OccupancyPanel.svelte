<script lang="ts">
  // What each pin of the track's devices is used for, device by device
  // (read-only; the pins are changed in the tabs of their tasks): a table
  // of the wired pins with their direction and purposes, a pin used twice
  // marked as a warning (a power relay lanes share is none, listed with
  // its lanes), an input with several purposes as allowed but worth a
  // check, and a short line for a device with none.
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import type { MessageKey, Params } from './lib/i18n';
  import { occupancy, purposeTexts } from './lib/occupancy';
  import { pinOptionText } from './lib/pinChoice';
  import type { SeenDevicePins, TrackForm } from './lib/profiles';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** The track profile as the form holds it. */
    track: TrackForm;
    /** The pins last seen of each device, by id, for their names. */
    seen?: SeenDevicePins;
  }

  let { t, track, seen = {} }: Props = $props();

  const devices = $derived(occupancy(track, seen));
  const nameOf = (device: { id: string; name: string }) => device.name.trim() || device.id;
</script>

<div class="occupancy">
  {#each devices as entry (entry.device.id)}
    {#if entry.pins.length === 0}
      <p class="muted">{t('profiles.occupancy.unused', { device: nameOf(entry.device) })}</p>
    {:else}
      <div class="table-frame compact fit">
        <table>
          <caption>{nameOf(entry.device)}</caption>
          <thead>
            <tr>
              <th scope="col">{t('profiles.occupancy.pin')}</th>
              <th scope="col">{t('profiles.occupancy.use')}</th>
              <th scope="col">{t('profiles.occupancy.purposes')}</th>
            </tr>
          </thead>
          <tbody>
            {#each entry.pins as pin (`${pin.use}:${pin.number}`)}
              <tr class:warning={pin.twice || pin.shared}>
                <td class="mono">{pinOptionText(pin)}</td>
                <td>{t(`profiles.occupancy.${pin.use}`)}</td>
                <td>
                  {#if pin.twice || pin.shared}
                    <strong class="twice">
                      <TriangleAlert />{t(
                        pin.twice ? 'profiles.occupancy.twice' : 'profiles.occupancy.shared',
                      )}
                    </strong>
                  {/if}
                  <ul>
                    {#each purposeTexts(pin) as text, index (index)}
                      <li>{t(text.key, text.params)}</li>
                    {/each}
                  </ul>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/each}
</div>

<style>
  .occupancy {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .occupancy > p {
    margin: 0;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .twice {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
</style>
