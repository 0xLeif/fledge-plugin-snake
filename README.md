# fledge-plugin-snake

Classic snake in your terminal — for when the build is taking a minute.

A plugin for [fledge](https://github.com/CorvidLabs/fledge).

## Install

```bash
fledge plugins install 0xLeif/fledge-plugin-snake
```

## Usage

```bash
fledge snake
```

### Controls

- Arrow keys or `WASD` to steer
- `p` to pause
- `q` or `Esc` to quit

High score is saved at `$FLEDGE_PLUGIN_DIR/state.json` (or `~/.fledge/plugins/fledge-plugin-snake/` when run standalone).

## License

MIT
