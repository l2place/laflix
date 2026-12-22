import { describe, expect, it } from 'vitest';
import { activeCue, parseVtt, parseVttTimestamp } from '@/components/player/vtt';

describe('WebVTT subtitle parser', () => {
  it('parses timestamps with and without hours and with comma decimals', () => {
    expect(parseVttTimestamp('00:00:01.500')).toBe(1.5);
    expect(parseVttTimestamp('01:02:03.250')).toBe(3723.25);
    expect(parseVttTimestamp('02:03.500')).toBe(123.5);
    expect(parseVttTimestamp('00:00:04,000')).toBe(4);
    expect(parseVttTimestamp('garbage')).toBeNull();
    expect(parseVttTimestamp('00:99.000')).not.toBeNull();
  });

  it('parses cues, skips headers/notes/styles and strips tags', () => {
    const vtt = `\uFEFFWEBVTT

NOTE this is a comment
spanning two lines

STYLE
::cue { color: white }

intro
00:00:01.000 --> 00:00:03.000 align:start position:10%
Hello <i>world</i> &amp; friends

00:00:03.500 --> 00:00:05.000
<v Speaker>Second line
continues here

00:00:06.000 --> 00:00:05.000
Inverted cue is skipped
`;
    const cues = parseVtt(vtt);
    expect(cues).toHaveLength(2);
    expect(cues[0]).toEqual({ start: 1, end: 3, text: 'Hello world & friends' });
    expect(cues[1]).toEqual({ start: 3.5, end: 5, text: 'Second line\ncontinues here' });
    expect(parseVtt('').length).toBe(0);
    expect(parseVtt('WEBVTT\n\nno timing line here').length).toBe(0);
  });

  it('finds the active cue at a given time', () => {
    const cues = parseVtt(`WEBVTT

00:00:01.000 --> 00:00:02.000
One

00:00:03.000 --> 00:00:04.000
Two

00:00:04.000 --> 00:00:06.000
Three
`);
    expect(activeCue(cues, 0.5)).toBeNull();
    expect(activeCue(cues, 1.2)?.text).toBe('One');
    expect(activeCue(cues, 2.0)).toBeNull();
    expect(activeCue(cues, 3.5)?.text).toBe('Two');
    expect(activeCue(cues, 4.0)?.text).toBe('Three');
    expect(activeCue(cues, 6.0)).toBeNull();
    expect(activeCue([], 1)).toBeNull();
  });
});
