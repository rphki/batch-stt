<script lang="ts">
  const paths = {
    play: 'M1 0l10 6-10 6z',
    pause: 'M1 0h3v12H1zM7 0h3v12H7z',
    previous: 'M0 0h2v12H0zM11 0v12L3 6z',
    next: 'M9 0h2v12H9zM0 0v12l8-6z',
    star: 'M5.500 0l1.500 3.700 4 .3-3.100 2.600 1 3.900-3.400-2.100-3.400 2.100 1-3.900L0 4l4-.3z',
    dot: 'M5.500 2a4 4 0 1 0 0 8 4 4 0 0 0 0-8z',
    // Two sparks: something the language model did.
    ai: 'M4.700 0c.5 3 1.500 4.100 4.500 4.700-3 .7-4 1.700-4.500 4.800C4.200 6.400 3.200 5.400.2 4.700 3.200 4.100 4.200 3 4.700 0zM9 7.200c.2 1.200.7 1.700 1.900 2-1.200.3-1.700.7-1.900 1.900-.2-1.200-.7-1.600-1.900-1.900 1.200-.3 1.700-.8 1.900-2z',
  };
  interface Props {
    name: keyof typeof paths;
    size?: number;
    label?: string;
    outline?: boolean;
  }
  let { name, size = 12, label, outline = false }: Props = $props();
</script>

<svg width={size} height={size} viewBox="0 0 11 12" role={label ? 'img' : undefined} aria-label={label} aria-hidden={!label}>
  <path d={paths[name]} fill={outline ? 'none' : 'currentColor'} stroke={outline ? 'currentColor' : undefined} />
</svg>

<style>
  svg { flex: none; overflow: visible; }
</style>
