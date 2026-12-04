import React from 'react';
import { PixelBox } from '../PixelBox/pixelbox';
import { SpecialCard, SpecialCardMeta, getSpecialCardInfo } from '../Card/card';
import { WinnerDraftOption } from '../../pages/Game/game.types';
import styles from '../../pages/Game/game.module.css';

interface WinnerDraftModalProps {
    options: WinnerDraftOption[] | null | undefined;
    timeRemaining: number | null;
    boxBorderColour: string;
    onPick: (choiceIndex: number) => void;
    onSkip: () => void;
}

export const WinnerDraftModal: React.FC<WinnerDraftModalProps> = React.memo(({
    options,
    timeRemaining,
    boxBorderColour,
    onPick,
    onSkip,
}) => {
    if (!options || options.length === 0) return null;

    return (
        <div className={styles.winnerDraftOverlay}>
            <PixelBox
                unclipped
                className={styles.winnerDraftPixelBox}
                innerClassName={styles.winnerDraftInner}
                borderColour={boxBorderColour}
                backgroundColour="#1a1a24"
            >
                <div className={styles.winnerDraftHeader}>
                    <h2 className={styles.winnerDraftTitle}>CHOOSE A CARD</h2>
                    {timeRemaining !== null && (
                        <span className={`${styles.winnerDraftTimer} ${timeRemaining <= 3 ? styles.seatTimerLow : ''}`}>
                            {timeRemaining}s
                        </span>
                    )}
                </div>

                <div className={styles.winnerDraftOptions}>
                    {options.map((opt, index) => {
                        const info = getSpecialCardInfo(opt.id, opt.description);

                        return (
                            <button
                                key={`draft-option-${opt.id}-${index}`}
                                type="button"
                                className={styles.winnerDraftOptionBtn}
                                onClick={() => onPick(index)}
                            >
                                <div className={styles.winnerDraftTooltip}>
                                    <strong>{info.label}</strong>
                                    <span className={styles.specialSelectionDesc}>{info.description}</span>
                                    <SpecialCardMeta info={info} />
                                </div>
                                <PixelBox
                                    className={styles.winnerDraftOptionBox}
                                    innerClassName={styles.winnerDraftOptionInner}
                                    borderColour={boxBorderColour}
                                    backgroundColour="#232332"
                                >
                                    <div className={styles.winnerDraftCardPreview}>
                                        <SpecialCard card={{ visibility: "visible", value: opt.id }} />
                                    </div>
                                    <div className={styles.winnerDraftOptionName}>{info.label}</div>
                                </PixelBox>
                            </button>
                        );
                    })}
                </div>

                <button
                    type="button"
                    className={styles.btnWrapper}
                    onClick={onSkip}
                >
                    <PixelBox innerClassName={styles.btnInner} borderColour={boxBorderColour}>
                        Skip
                    </PixelBox>
                </button>
            </PixelBox>
        </div>
    );
});
