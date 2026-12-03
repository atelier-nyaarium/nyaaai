// Commands as a person pastes them.

////////////////////////////////
//  Constants

const PLAIN = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_./:,@+";

////////////////////////////////
//  Functions & Helpers

function quoted(text: string): string {
	if (text !== "" && [...text].every((char) => PLAIN.includes(char))) return text;
	return `'${text.replaceAll("'", "'\\''")}'`;
}

/** For a POSIX shell. */
export function shellLine(program: string, args: readonly string[], cwd?: string): string {
	const command = [program, ...args].map(quoted).join(" ");
	if (cwd === undefined) return command;
	// `cd` reads a dash as an option.
	return `cd ${quoted(cwd.startsWith("-") ? `./${cwd}` : cwd)} && ${command}`;
}
