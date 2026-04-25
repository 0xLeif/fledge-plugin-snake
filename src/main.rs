use anyhow::{Context, Result};
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind},
    execute, queue,
    style::{Color, Print, ResetColor, SetBackgroundColor, SetForegroundColor},
    terminal::{self, Clear, ClearType},
};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const BOARD_W: u16 = 32;
const BOARD_H: u16 = 18;
const INITIAL_TICK_MS: u64 = 120;
const MIN_TICK_MS: u64 = 55;
const SPEEDUP_PER_FOOD_MS: u64 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    fn opposite(self) -> Direction {
        match self {
            Direction::Up => Direction::Down,
            Direction::Down => Direction::Up,
            Direction::Left => Direction::Right,
            Direction::Right => Direction::Left,
        }
    }

    fn delta(self) -> (i16, i16) {
        match self {
            Direction::Up => (0, -1),
            Direction::Down => (0, 1),
            Direction::Left => (-1, 0),
            Direction::Right => (1, 0),
        }
    }
}

struct Game {
    snake: VecDeque<(u16, u16)>,
    dir: Direction,
    next_dir: Direction,
    food: (u16, u16),
    score: u32,
    paused: bool,
    dead: bool,
    tick_ms: u64,
}

impl Game {
    fn new() -> Self {
        let mid_x = BOARD_W / 2;
        let mid_y = BOARD_H / 2;
        let mut snake = VecDeque::new();
        snake.push_back((mid_x, mid_y));
        snake.push_back((mid_x - 1, mid_y));
        snake.push_back((mid_x - 2, mid_y));

        let food = spawn_food(&snake);
        Self {
            snake,
            dir: Direction::Right,
            next_dir: Direction::Right,
            food,
            score: 0,
            paused: false,
            dead: false,
            tick_ms: INITIAL_TICK_MS,
        }
    }

    fn step(&mut self) {
        if self.paused || self.dead {
            return;
        }
        self.dir = self.next_dir;
        let (dx, dy) = self.dir.delta();
        let head = *self.snake.front().expect("snake non-empty");
        let new_x = head.0 as i16 + dx;
        let new_y = head.1 as i16 + dy;

        if new_x < 0 || new_x >= BOARD_W as i16 || new_y < 0 || new_y >= BOARD_H as i16 {
            self.dead = true;
            return;
        }
        let new_head = (new_x as u16, new_y as u16);

        let ate = new_head == self.food;
        let body_iter = if ate {
            self.snake.iter()
        } else {
            // The tail will move out of the way before the head arrives.
            let mut iter = self.snake.iter();
            iter.next_back();
            iter
        };
        if body_iter.clone().any(|seg| *seg == new_head) {
            self.dead = true;
            return;
        }

        self.snake.push_front(new_head);
        if ate {
            self.score += 1;
            self.tick_ms = self
                .tick_ms
                .saturating_sub(SPEEDUP_PER_FOOD_MS)
                .max(MIN_TICK_MS);
            self.food = spawn_food(&self.snake);
        } else {
            self.snake.pop_back();
        }
    }

    fn try_turn(&mut self, dir: Direction) {
        if dir != self.dir.opposite() {
            self.next_dir = dir;
        }
    }
}

fn spawn_food(snake: &VecDeque<(u16, u16)>) -> (u16, u16) {
    let mut rng = rand::thread_rng();
    loop {
        let candidate = (
            rng.gen_range(0..BOARD_W),
            rng.gen_range(0..BOARD_H),
        );
        if !snake.iter().any(|seg| *seg == candidate) {
            return candidate;
        }
    }
}

fn main() -> Result<()> {
    let mut high_score = load_high_score().unwrap_or(0);

    let mut stdout = io::stdout();
    terminal::enable_raw_mode().context("entering raw mode")?;
    execute!(stdout, terminal::EnterAlternateScreen, cursor::Hide)?;

    let result = run(&mut stdout, &mut high_score);

    execute!(stdout, cursor::Show, terminal::LeaveAlternateScreen)?;
    terminal::disable_raw_mode().ok();

    match result {
        Ok(final_score) => {
            if final_score > high_score {
                high_score = final_score;
                let _ = save_high_score(high_score);
                println!("New high score: {final_score}!");
            } else {
                println!("Score: {final_score}   (high: {high_score})");
            }
            Ok(())
        }
        Err(e) => Err(e),
    }
}

fn run<W: Write>(stdout: &mut W, high_score: &mut u32) -> Result<u32> {
    let mut game = Game::new();
    let mut last_tick = Instant::now();

    loop {
        draw(stdout, &game, *high_score)?;

        let timeout = Duration::from_millis(game.tick_ms)
            .saturating_sub(last_tick.elapsed());

        if event::poll(timeout)? {
            if let Event::Key(KeyEvent {
                code,
                kind: KeyEventKind::Press,
                ..
            }) = event::read()?
            {
                match code {
                    KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
                        return Ok(game.score);
                    }
                    KeyCode::Char('p') | KeyCode::Char('P') => {
                        if !game.dead {
                            game.paused = !game.paused;
                        }
                    }
                    KeyCode::Char('r') | KeyCode::Char('R') if game.dead => {
                        game = Game::new();
                        last_tick = Instant::now();
                    }
                    KeyCode::Up | KeyCode::Char('w') | KeyCode::Char('W') => {
                        game.try_turn(Direction::Up);
                    }
                    KeyCode::Down | KeyCode::Char('s') | KeyCode::Char('S') => {
                        game.try_turn(Direction::Down);
                    }
                    KeyCode::Left | KeyCode::Char('a') | KeyCode::Char('A') => {
                        game.try_turn(Direction::Left);
                    }
                    KeyCode::Right | KeyCode::Char('d') | KeyCode::Char('D') => {
                        game.try_turn(Direction::Right);
                    }
                    _ => {}
                }
            }
        }

        if last_tick.elapsed() >= Duration::from_millis(game.tick_ms) {
            game.step();
            last_tick = Instant::now();
        }
    }
}

fn draw<W: Write>(stdout: &mut W, game: &Game, high_score: u32) -> Result<()> {
    queue!(stdout, Clear(ClearType::All), cursor::MoveTo(0, 0))?;

    let title = format!(" snake — score: {}   high: {} ", game.score, high_score);
    queue!(
        stdout,
        SetForegroundColor(Color::Cyan),
        Print(&title),
        ResetColor,
        cursor::MoveTo(0, 1),
    )?;

    queue!(stdout, Print("┌"))?;
    for _ in 0..BOARD_W * 2 {
        queue!(stdout, Print("─"))?;
    }
    queue!(stdout, Print("┐"))?;

    for y in 0..BOARD_H {
        queue!(stdout, cursor::MoveTo(0, y + 2), Print("│"))?;
        for x in 0..BOARD_W {
            let pos = (x, y);
            if let Some(head) = game.snake.front() {
                if pos == *head {
                    queue!(
                        stdout,
                        SetForegroundColor(Color::Green),
                        Print("● "),
                        ResetColor,
                    )?;
                    continue;
                }
            }
            if game.snake.iter().skip(1).any(|seg| *seg == pos) {
                queue!(
                    stdout,
                    SetForegroundColor(Color::DarkGreen),
                    Print("○ "),
                    ResetColor,
                )?;
            } else if pos == game.food {
                queue!(
                    stdout,
                    SetForegroundColor(Color::Red),
                    Print("✦ "),
                    ResetColor,
                )?;
            } else {
                queue!(stdout, Print("  "))?;
            }
        }
        queue!(stdout, Print("│"))?;
    }

    queue!(stdout, cursor::MoveTo(0, BOARD_H + 2), Print("└"))?;
    for _ in 0..BOARD_W * 2 {
        queue!(stdout, Print("─"))?;
    }
    queue!(stdout, Print("┘"))?;

    queue!(stdout, cursor::MoveTo(0, BOARD_H + 3))?;
    if game.dead {
        queue!(
            stdout,
            SetBackgroundColor(Color::Red),
            SetForegroundColor(Color::White),
            Print(" GAME OVER "),
            ResetColor,
            Print("  press r to restart, q to quit"),
        )?;
    } else if game.paused {
        queue!(
            stdout,
            SetForegroundColor(Color::Yellow),
            Print(" PAUSED "),
            ResetColor,
            Print("  press p to resume"),
        )?;
    } else {
        queue!(
            stdout,
            SetForegroundColor(Color::DarkGrey),
            Print("arrows/wasd · p pause · q quit"),
            ResetColor,
        )?;
    }

    stdout.flush()?;
    Ok(())
}

#[derive(Serialize, Deserialize, Default)]
struct State {
    high_score: u32,
}

fn state_path() -> Option<PathBuf> {
    let dir = std::env::var("FLEDGE_PLUGIN_DIR")
        .map(PathBuf::from)
        .ok()
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                PathBuf::from(h)
                    .join(".fledge")
                    .join("plugins")
                    .join("fledge-plugin-snake")
            })
        })?;
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join("state.json"))
}

fn load_high_score() -> Option<u32> {
    let path = state_path()?;
    if !path.exists() {
        return None;
    }
    let raw = fs::read_to_string(&path).ok()?;
    let state: State = serde_json::from_str(&raw).ok()?;
    Some(state.high_score)
}

fn save_high_score(score: u32) -> Result<()> {
    let path = state_path().context("resolving state path")?;
    let json = serde_json::to_string_pretty(&State { high_score: score })?;
    fs::write(&path, json)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snake_starts_with_three_segments() {
        let game = Game::new();
        assert_eq!(game.snake.len(), 3);
        assert_eq!(game.score, 0);
        assert!(!game.dead);
    }

    #[test]
    fn step_moves_head_in_current_direction() {
        let mut game = Game::new();
        game.food = (0, 0);
        let head_before = *game.snake.front().unwrap();
        game.step();
        let head_after = *game.snake.front().unwrap();
        assert_eq!(head_after, (head_before.0 + 1, head_before.1));
    }

    #[test]
    fn cannot_reverse_into_self() {
        let mut game = Game::new();
        game.try_turn(Direction::Left);
        assert_eq!(game.next_dir, Direction::Right);
    }

    #[test]
    fn turning_perpendicular_works() {
        let mut game = Game::new();
        game.try_turn(Direction::Up);
        assert_eq!(game.next_dir, Direction::Up);
    }

    #[test]
    fn hitting_wall_kills_snake() {
        let mut game = Game::new();
        game.snake.clear();
        game.snake.push_front((0, 5));
        game.dir = Direction::Left;
        game.next_dir = Direction::Left;
        game.step();
        assert!(game.dead);
    }

    #[test]
    fn eating_food_grows_snake_and_scores() {
        let mut game = Game::new();
        let head = *game.snake.front().unwrap();
        let len_before = game.snake.len();
        game.food = (head.0 + 1, head.1);
        game.dir = Direction::Right;
        game.next_dir = Direction::Right;
        game.step();
        assert_eq!(game.snake.len(), len_before + 1);
        assert_eq!(game.score, 1);
    }

    #[test]
    fn pause_blocks_step() {
        let mut game = Game::new();
        game.paused = true;
        let head_before = *game.snake.front().unwrap();
        game.step();
        let head_after = *game.snake.front().unwrap();
        assert_eq!(head_before, head_after);
    }

    #[test]
    fn opposite_directions_are_correct() {
        assert_eq!(Direction::Up.opposite(), Direction::Down);
        assert_eq!(Direction::Right.opposite(), Direction::Left);
    }
}
