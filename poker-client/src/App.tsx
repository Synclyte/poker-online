import { useEffect } from 'react';
import { BrowserRouter as Router, Routes, Route } from 'react-router-dom';
import { SocketProvider } from './context/socketcontext';
import { ToastProvider } from './context/toastcontext';
import { SettingsProvider } from './context/settingscontext';
import { soundManager } from './utils/sound';

import { Home } from './pages/Home/home';
import { Lobby } from './pages/Lobby/lobby';
import { Game } from './pages/Game/game';

export default function App() {
    useEffect(() => {
        soundManager.initGlobalListeners();
    }, []);

    return (
        <SettingsProvider>
            <ToastProvider>
                <SocketProvider>
                    <Router>
                        <Routes>
                            <Route path="/" element={<Home />} />
                            <Route path="/lobby/:roomId" element={<Lobby />} />
                            <Route path="/game/:roomId" element={<Game />} />
                        </Routes>
                    </Router>
                </SocketProvider>
            </ToastProvider>
        </SettingsProvider>
    );
}