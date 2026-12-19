/** One batch of the game's log, a line per row. The log draws it through `memo`, once per batch. */
export function LogLines({ id, lines }: { id: number; lines: readonly string[] }) {
  return (
    <div data-chunk={id}>
      {lines.map((line, index) => (
        <div key={index} data-log-line className="min-h-[1lh] break-all whitespace-pre-wrap">
          {line}
        </div>
      ))}
    </div>
  );
}
