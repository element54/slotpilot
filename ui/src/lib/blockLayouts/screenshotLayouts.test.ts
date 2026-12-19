import { describe, expect, it } from 'vitest';
import {
  exampleImages,
  exampleLayout,
  examplePluginBlock,
  missingBlock,
  missingBlockLayout,
  pluginBlockLayout,
  type LayoutFile as ScriptLayout,
} from '../../../scripts/screenshotLayouts';
import examplePlugin from '../../../../examples/plugins/board-view/extension.json';
import { blockEntry } from '../views/blockEntries';
import { presentVariants, type LayoutFile } from './format';
import { layoutProblems } from './validate';

// The layouts the handbook's pictures show (`ui/scripts/screenshots.ts`).
describe('the layouts of the screenshots', () => {
  const layouts: LayoutFile[] = [exampleLayout, missingBlockLayout, pluginBlockLayout];
  const typesOf = (layout: ScriptLayout) =>
    presentVariants(layout).flatMap(({ variant }) => variant.blocks.map((block) => block.block));

  it('keep the rules of the format', () => {
    for (const layout of layouts) expect(layoutProblems(layout)).toEqual([]);
  });

  it('use blocks there are, but the one of a plugin that is missing', () => {
    expect(typesOf(exampleLayout).filter((type) => blockEntry(type) === null)).toEqual([]);
    expect(typesOf(missingBlockLayout).filter((type) => blockEntry(type) === null)).toEqual([
      missingBlock,
    ]);
  });

  it('use blocks there are and the one of the example plugin', () => {
    expect(typesOf(pluginBlockLayout).filter((type) => blockEntry(type) === null)).toEqual([
      examplePluginBlock,
    ]);
    const blocks = examplePlugin.plugins.flatMap((plugin) =>
      plugin.blocks.map((block) => `${examplePlugin.id}/${plugin.id}.${block.name}`),
    );
    expect(blocks).toContain(examplePluginBlock);
  });

  it('bring every image the example names', () => {
    const images = presentVariants(exampleLayout).flatMap(({ variant }) =>
      variant.blocks.flatMap((block) => (block.image === undefined ? [] : [block.image])),
    );
    expect([...new Set(images)].sort()).toEqual(Object.keys(exampleImages).sort());
  });
});
