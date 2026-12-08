export function isValidPlayerName(name: string): boolean {
    if (typeof name !== "string") return false;
    for (let i = 0; i < name.length; i++) {
        const code = name.charCodeAt(i);
        if (code < 32 || code > 255 || code === 127) return false;
    }
    const sanitized = name.trim().replace(/ +/g, ' ');
    return sanitized.length >= 3 && sanitized.length <= 12;
}
