import React, { createContext, useContext, useEffect, useState, ReactNode } from 'react';
import { io, Socket } from 'socket.io-client';
import { hasSpecialCardCatalog, setSpecialCardCatalog } from '../pages/Game/specialCardCatalog';
import { SpecialCardMetadata } from '../pages/Game/game.types';

const getSocketUrl = () => {
    if (typeof window !== 'undefined') {
        const { hostname, protocol } = window.location;
        if (hostname === 'localhost' || hostname === '127.0.0.1') {
            return `${protocol}//${hostname}:3000`;
        }
        return window.location.origin;
    }
    return 'http://localhost:3000';
};

const SOCKET_URL = getSocketUrl();

interface SocketContextType {
    socket: Socket | null;
    isConnected: boolean;
    catalogVersion: number;
}

const SocketContext = createContext<SocketContextType>({
    socket: null,
    isConnected: false,
    catalogVersion: 0,
});

export const useSocket = () => useContext(SocketContext);

interface SocketProviderProps {
    children: ReactNode;
}

export const SocketProvider: React.FC<SocketProviderProps> = ({ children }) => {
    const [socket, setSocket] = useState<Socket | null>(null);
    const [isConnected, setIsConnected] = useState(false);
    const [catalogVersion, setCatalogVersion] = useState(0);

    useEffect(() => {
        const clientSocket = io(SOCKET_URL, {
            transports: ['websocket'], 
        });

        setSocket(clientSocket);

        clientSocket.on('specialCardCatalog', (entries: SpecialCardMetadata[]) => {
            if (Array.isArray(entries)) {
                setSpecialCardCatalog(entries);
                setCatalogVersion(v => v + 1);
            }
        });

        // when connecting, check whether client had an active game
        // if they did, reconnect them to the game
        clientSocket.on('connect', () => {
            setIsConnected(true);
            if (!hasSpecialCardCatalog()) {
                clientSocket.emit('getSpecialCardCatalog');
            }

            const sessionToken = localStorage.getItem('sessionToken');
            if (sessionToken) {
                clientSocket.emit('reconnectGame', sessionToken);
            }
        });

        clientSocket.on('disconnect', () => {
            setIsConnected(false);
        });

        return () => {
            clientSocket.disconnect();
        };
    }, []);

    return (
        <SocketContext.Provider value={{ socket, isConnected, catalogVersion }}>
            {children}
        </SocketContext.Provider>
    );
};