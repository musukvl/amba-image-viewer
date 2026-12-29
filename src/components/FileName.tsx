// Truncate the stem first so that a camera JPEG and a processed JPEG stay distinct.
export function FileName({ name, className }: { name: string; className: string }) {
  const suffix = name.match(/(?:\.arw)?\.(?:jpe?g|arw|xmp|amba)$/i)?.[0] ?? "";
  return (
    <span className={`${className} file-name`} title={name}>
      <span>{name.slice(0, name.length - suffix.length)}</span>
      {suffix}
    </span>
  );
}
