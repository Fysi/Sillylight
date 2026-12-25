//! The jokes. Each one follows its whole plain fact, so it must make sense after every form the fact can take.
//!
//! The joke is on the weather or on us, never on the reader, their area or their garden. It adds no fact of its
//! own, promises nothing and gives no advice. No joke is used for two facts, so that none comes back early.

use crate::numbers::is_likely;
use sl_core::Say;

/// Below this the ground can freeze, and ice is never funny. Our judgement.
const ICE_POSSIBLE_BELOW_C: i16 = 4;
/// The lowest heatwave threshold the Met Office uses anywhere in the UK, and heat is never funny.
const HEAT_FROM_C: i16 = 25;

/// Always the same list for the same kind of fact, or one that shares no joke with it, or an empty one.
/// [`sl_core::say::speak`] picks by position, so a joke in two lists could come back early.
pub const fn asides(say: &Say) -> &'static [&'static str] {
    match *say {
        // Ice, flood, storm damage, heat, lightning, snow on roads. Fog kills drivers too.
        Say::HeavyRain { .. }
        | Say::Snow { .. }
        | Say::Thunder { .. }
        | Say::StrongWind { .. }
        | Say::Fog { .. }
        | Say::Ice { .. }
        | Say::Heat { .. }
        | Say::WarningInForce
        | Say::WindscreenMaybe { .. }
        | Say::WindscreenIcy { .. }
        | Say::FirstFrost { .. } => &[],
        // Something is wrong with the numbers, and a joke would hide it.
        Say::NoForecast
        | Say::OldForecast { .. }
        | Say::Uncalibrated
        | Say::Missing { .. }
        | Say::WarningsUnchecked
        | Say::NoWarningsSource { .. }
        | Say::ScanHasGaps { .. }
        | Say::TrackRecord { of: 0, .. }
        | Say::Score { of: 0, .. }
        | Say::NoMisses { days: 0 } => &[],

        Say::Dry { .. } => &[
            "The sky has agreed to behave, though we did not get it in writing.",
            "What happens after that is between the clouds and their conscience.",
            "The rain has other people to disappoint first.",
            "We checked twice, because we have met this sky before.",
            "A rare case of the sky minding its own business.",
            "Our solicitor insisted on the word until.",
            "The rain is closed for staff training.",
            "The ducks have asked who authorised this.",
            "This is how umbrellas get left on buses.",
            "The drizzle had some annual leave to use up.",
            "The raincoats are in the hall, talking about us.",
        ],
        Say::RainLikely { .. } => &[
            "Somewhere up there, a cloud is picking its moment.",
            "The rain has been looking forward to this.",
            "The sky has made plans and did not ask about yours.",
            "We would love to be wrong, and we have had the practice.",
            "If nobody is in, it will leave itself with a neighbour.",
            "The usual puddles have been notified.",
            "Like a sofa delivery, it declines to be more specific.",
            "It has rung ahead, so nobody can pretend to be out.",
            "We were not sure how to bring it up.",
            "We suspect somebody has washed a car.",
            "By long tradition, the umbrella is somewhere else.",
        ],
        Say::RainPossible { .. } => &[
            "The sky has not decided, and resents being asked.",
            "This is the rain saying we must have lunch sometime.",
            "It says it is just looking, thank you.",
            "Picture a cloud tossing a slightly bent coin.",
            "The rain is on the bench, but it has started doing stretches.",
            "It said it might pop in, so now nobody can settle.",
            "We were close to a firm answer when the biscuits arrived.",
            "The rain has replied maybe, and asks who else is coming.",
            "We wrote it down in pencil and did not press hard.",
        ],
        // Nothing here may take the rain for granted.
        Say::Showers { chance, .. } if !is_likely(chance) => &[
            "The clouds are keeping their options open.",
            "Several clouds have expressed an interest, and none has committed.",
            "It could turn up in instalments, or not bother.",
            "We held the door for them too early, and now it is awkward.",
            "This is how sandwiches come to be eaten in a parked car.",
            "The umbrella has been put on standby and is telling everyone.",
            "If they come, someone will say it is only spitting.",
            "They may have gone to the wrong village hall.",
            "They are a maybe, like the man who said he could get us a marquee.",
        ],
        Say::Showers { .. } => &[
            "It will stop just long enough to be believed.",
            "Each one will arrive as if the last had never happened.",
            "The gaps are real, but they are not loyal.",
            "The sky has found the switch and is enjoying it.",
            "The umbrella has asked to see a rota.",
            "There is no correct wiper setting for this.",
            "Wet and dry are on a job share, and neither leaves notes.",
            "Somebody in a doorway will keep saying it looks like stopping.",
            "The office printer works on the same principle.",
            "The rain will leave, then come back for its umbrella.",
        ],
        Say::WetAllDay { .. } => &[
            "The sky cleared its diary for this.",
            "If it stops, it is only drawing breath.",
            "We looked for a gap and came back wet.",
            "We have had this one laminated.",
            "The rain has brought a flask and a crossword.",
            "It has got us out of a long walk, and we are trying to look sad.",
            "We tried saying it in a kinder voice, and it was still wet.",
            "A duck has described it as a bit much.",
            "The dry interval was cancelled owing to lack of interest.",
        ],
        Say::RainEasing { .. } => &[
            "It has made its point.",
            "It will leave like a guest with one more story.",
            "Even clouds have somewhere else to be.",
            "We will believe it when we hear it stop.",
            "We have started stacking the chairs, as a hint.",
            "A leaving card is going round. Most of us have put All the best.",
            "It has slapped its knees and said right, then.",
            "The puddles are staying on in an advisory capacity.",
            "It wants it known that it was leaving anyway.",
        ],
        Say::Cold { feels_c, .. } if feels_c >= ICE_POSSIBLE_BELOW_C => &[
            "Any sun is there for decoration.",
            "The weather has run out of warm and is checking the back.",
            "Warmth is available in other months.",
        ],
        Say::Cold { .. } => &[],
        Say::Temperatures { low_c, high_c, .. } if low_c >= ICE_POSSIBLE_BELOW_C && high_c < HEAT_FROM_C => {
            &[
                "Nobody will write a song about it.",
                "Someone will call that warm, and someone will call it a disgrace.",
                "We checked, and it is not our fault.",
                "We held a public consultation, and every reply was about parking.",
                "The technical term for this is mustn't grumble.",
                "Cardigans are a matter for individual conscience.",
                "We did a drum roll for that, and now feel silly.",
                "The office thermostat has asked to be left out of this.",
                "There will be a silent dispute about a window.",
                "It would sound far more impressive in Fahrenheit.",
            ]
        }
        Say::Temperatures { .. } => &[],
        Say::TrackRecord { .. } => &[
            "We mark our own homework, and we use the red pen.",
            "The clouds keep no records, so it falls to us.",
            "Nobody asked us to count, which is how you know we mean it.",
        ],
        Say::Disagreement { .. } => &[
            "The two are no longer speaking.",
            "We have put them side by side and left the room.",
            "One of them is about to be very smug.",
            "The clouds have yet to pick a favourite.",
        ],

        Say::WashingOut { .. } => &[
            "The weather has offered to help, which is suspicious.",
            "The tumble dryer may take it personally.",
            "Free drying, from a sky that usually charges.",
            "The clouds have been told, and are pretending not to mind.",
            "We have written to the pigeons.",
            "The weather has made it clear that it does not iron.",
            "The shirts may wave, and somebody will wave back by mistake.",
            "The pegs have been briefed, and one of them took notes.",
            "A neighbour will call it good drying weather, with real feeling.",
        ],
        Say::WashingSlow { .. } => &[
            "The air is not putting its back into it.",
            "This is drying in the sense that glaciers are moving.",
            "It will get there in the end, as Mondays do.",
        ],
        Say::WashingIndoors => &[
            "We asked the weather to help and it looked at its shoes.",
            "The clothes horse has been expecting this.",
            "The outdoors is not taking on laundry at present.",
            "The washing line has been suspended on full pay.",
            "Jeans and towels should expect delays.",
            "It went out once, and did not care for it.",
            "The pegs are working from home.",
            "Several doors will be wearing shirts.",
            "The banister has agreed to cover the shift.",
            "The socks took it well, though one is unaccounted for.",
        ],
        Say::DriestHour { .. } => &[
            "There was a shortlist, and there were tears.",
            "We have met the other hours, and this is the nice one.",
            "The rest of the day has lodged an appeal.",
            "Please leave it as you would wish to find it.",
            "It is the sort of hour that uses a coaster.",
            "We asked for a drier hour and were given a look.",
            "It may not be reserved with a towel.",
        ],
        Say::NoDryHour { .. } => &[
            "The word best is working very hard there.",
            "We ranked them all anyway, out of stubbornness.",
            "It was not a strong field.",
            "Third prize. First and second were not awarded.",
            "We tried to leave it blank. The form refused.",
            "It is the last sandwich left, and it is egg.",
            "The other hours have been asked to stay behind.",
            "It was chosen the way minute-takers are chosen.",
        ],

        Say::RainbowNow { .. } => &[
            "We have never found the gold, and we have a radar.",
            "Technically it is rain with good lighting.",
            "The sky is showing off, and for once we approve.",
        ],
        Say::RainbowUnlikely => &[
            "The sun and the rain could not find a date that suited them both.",
            "The sky is not in that sort of mood.",
            "We keep checking, because it beats the paperwork.",
        ],
        Say::SunsetGood { .. } => &[
            "The sky asked us not to make a fuss, so this is us not making one.",
            "We take no credit, though we did consider it.",
            "The sky's good side is the west.",
        ],
        Say::SunsetFair { .. } => &[
            "Somewhere between a painting and a damp wall.",
            "It could be lovely, or it could just get dark.",
            "The sky has the colours and is unsure about using them.",
        ],
        Say::SunsetGrey { .. } => &[
            "It will get dark on schedule, without the ceremony.",
            "The sun will be leaving by the back door.",
            "Expect grey, then a more serious grey.",
            "All seats have a restricted view.",
            "This one may be better on the radio.",
            "The sun prefers to get changed behind a towel.",
            "Somebody will claim to have seen a bit of pink.",
            "We are too polite to ask the cloud to move.",
            "Those who enjoy looking at porridge are in for a treat.",
        ],

        Say::MomentTooFar { .. } => &[
            "Ask the clouds now and they would only make something up.",
            "The weather itself has not been told yet.",
            "We could guess, but then we would have to live with it.",
        ],
        // With one or two versions these would be about nobody.
        Say::MomentCount { of: 0..=2, .. } => &[],
        Say::MomentCount { .. } => &[
            "Only one of them gets to happen.",
            "We know them all by name, which is not healthy.",
            "The sky has not said which one it is rehearsing.",
        ],
        Say::MomentSettled { .. } => &[
            "We have stopped pacing.",
            "We asked three times, and for once the sky stuck to its story.",
            "The sky rarely makes up its mind, so we wrote it down.",
        ],
        Say::MomentFlipped { .. } => &[
            "We have had words with it.",
            "It did not apologise.",
            "Somewhere out at sea, one small swirl has a lot to answer for.",
        ],
        Say::MomentTossUp { .. } => &[
            "We considered a coin, but the coin wanted no part in it.",
            "The sky is enjoying the attention.",
            "This is the honest answer. The satisfying one is not ready.",
        ],
        Say::MomentFinal { .. } => &[
            "It is out of our hands now, and it was never really in them.",
            "We will be watching from behind the sofa.",
            "The rest is up to the sky, which does not read these.",
        ],

        Say::MomentChance { .. } => &[
            "The clouds were asked for comment and drifted off.",
            "That is one number, and it is braver than it looks.",
            "We would show our working, but it has not arrived.",
        ],

        Say::MomentCollecting => &[
            "Like buses, they tend to turn up all at once.",
            "They were all told the same time and place.",
            "One of them has stopped to talk to somebody.",
            "Each one has to be signed for, and we have one pen.",
        ],

        Say::Score { .. } => &[
            "The sky has never once been wrong, which is irritating.",
            "It is going on the fridge either way.",
            "In our defence, the clouds never show their working.",
        ],
        Say::TooEarlyToScore { .. } => &[
            "Ask again when there is enough to be embarrassed about.",
            "A small sample makes a poor boast.",
            "We are trying not to read anything into it.",
        ],
        Say::WorstMiss { .. } => &[
            "We have no excuse, only this sentence.",
            "The cloud in question has not returned our calls.",
            "We put it first so that we have to look at it.",
        ],
        Say::NoMisses { .. } => &[
            "We are not used to this and would like to sit down.",
            "We rang home to say so, and were asked if it would rain.",
            "We are saying so quietly, in case the sky hears.",
            "We had hoped to work it into conversation more naturally.",
            "We shook the complaints box, in case it was stuck.",
            "There is a small cake in the office, and nobody will say why.",
        ],

        Say::SunToday { .. } => &[
            "The sun will be punctual. The clouds make no such promise.",
            "We worked out the angles, and the clouds missed the meeting.",
            "The sun is coming 93 million miles, so a cloud would be rude.",
        ],
        Say::NoSunOn { .. } => &[
            "The sun has sent its apologies.",
            "The sun will pass by without stopping.",
            "The sun is taking the scenic route.",
        ],
        Say::SunReturns { .. } => &[
            "It has not forgotten. It just does not write.",
            "The sun keeps a strict calendar and ignores all requests.",
            "We have this on good authority, the authority being geometry.",
        ],
        Say::SunLeaves { .. } => &[
            "It says it is nothing personal.",
            "It will be back, and it will act as if nothing happened.",
            "It goes low, then sulks behind whatever is tallest.",
        ],
        Say::SunNeverLeaves => &[
            "The clouds have seen this and are preparing a response.",
            "It is as close to a promise as the sun will sign.",
            "The sun rarely commits to anything like this.",
        ],
        Say::NoDirectSun => &[
            "The sun gets 365 chances a year and has taken none of them.",
            "The sun has been told, and regrets nothing.",
            "We checked every day of the year, in case one slipped through.",
        ],
        Say::BestSeat { .. } => &[
            "Cats find this sort of spot without a laser scan.",
            "The chair will not move itself, though we did ask.",
            "We used an aeroplane to place a chair.",
        ],
        Say::Overhead { .. } => &[
            "If it was a van, it has probably moved on.",
            "The laser asked no questions.",
            "We would check, but the aeroplane has gone home.",
        ],
    }
}
